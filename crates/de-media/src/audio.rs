// SPDX-License-Identifier: GPL-3.0-or-later
//! Ton aus Themes über die Lautsprecher des PCs (Windows Media Foundation zum Dekodieren,
//! WASAPI zur Ausgabe). Läuft in Schleife in einem eigenen Thread, bis der `AudioPlayer`
//! fallen gelassen wird.
//!
//! Lautstärke, Stumm und „stumm, wenn eine andere Anwendung Ton abspielt“ gelten für alle
//! Player zugleich (siehe [`set_volume`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static VOLUME: AtomicU32 = AtomicU32::new(80);
static MUTED: AtomicBool = AtomicBool::new(false);
static MUTE_OTHERS: AtomicBool = AtomicBool::new(false);

/// Gemeinsame Lautstärke (0–100), Stumm und „stumm, wenn andere Ton abspielen“.
pub fn set_volume(volume: u8, muted: bool, mute_others: bool) {
    VOLUME.store(volume.min(100) as u32, Ordering::Relaxed);
    MUTED.store(muted, Ordering::Relaxed);
    MUTE_OTHERS.store(mute_others, Ordering::Relaxed);
}

/// Dateiendungen, die als Ton angenommen werden.
pub const AUDIO_EXTENSIONS: [&str; 7] = ["mp3", "wav", "m4a", "aac", "wma", "flac", "ogg"];

pub fn is_audio_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Spielt eine Datei in Schleife ab, solange er lebt.
pub struct AudioPlayer {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    path: PathBuf,
}

impl AudioPlayer {
    /// Startet die Wiedergabe. `gain`: Lautstärke dieser Datei (0–1, zusätzlich zur gemeinsamen).
    pub fn start(path: &Path, gain: f32) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let p = path.to_path_buf();
        let gain = gain.clamp(0.0, 1.0);
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                #[cfg(windows)]
                if let Err(e) = imp::run(&p, gain, &s2) {
                    eprintln!("Ton: {e}");
                }
                #[cfg(not(windows))]
                let _ = (&p, gain, &s2);
            })
            .ok();
        Self {
            stop,
            thread,
            path: path.to_path_buf(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Wirksamer Faktor aus gemeinsamer Lautstärke, Stumm und anderen Anwendungen.
fn level(others_playing: bool) -> f32 {
    if MUTED.load(Ordering::Relaxed) || (others_playing && MUTE_OTHERS.load(Ordering::Relaxed)) {
        return 0.0;
    }
    let v = VOLUME.load(Ordering::Relaxed) as f32 / 100.0;
    // etwa gehörrichtig
    v * v
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::core::{Interface, PCWSTR};

    const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

    struct Reader {
        reader: IMFSourceReader,
        channels: u16,
        rate: u32,
    }

    fn open(path: &Path) -> Result<Reader, String> {
        crate::video::ensure_mf_pub().map_err(|e| e.to_string())?;
        let w = crate::video::wide_pub(path);
        unsafe {
            let reader =
                MFCreateSourceReaderFromURL(PCWSTR(w.as_ptr()), None).map_err(|e| e.message())?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(|e| e.message())?;
            reader
                .SetStreamSelection(AUDIO, true)
                .map_err(|_| "keine Tonspur".to_string())?;
            let mt = MFCreateMediaType().map_err(|e| e.message())?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|e| e.message())?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)
                .map_err(|e| e.message())?;
            reader
                .SetCurrentMediaType(AUDIO, None, &mt)
                .map_err(|e| e.message())?;
            let cur = reader.GetCurrentMediaType(AUDIO).map_err(|e| e.message())?;
            let channels = cur.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as u16;
            let rate = cur
                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .unwrap_or(48_000);
            if channels == 0 || channels > 8 || !(8_000..=384_000).contains(&rate) {
                return Err("Tonformat nicht unterstützt".into());
            }
            Ok(Reader {
                reader,
                channels,
                rate,
            })
        }
    }

    impl Reader {
        /// Nächster Block Samples (float, verschachtelt) oder `None` am Ende.
        fn read(&mut self) -> Result<Option<Vec<f32>>, String> {
            loop {
                let mut flags = 0u32;
                let mut sample: Option<IMFSample> = None;
                unsafe {
                    self.reader
                        .ReadSample(AUDIO, 0, None, Some(&mut flags), None, Some(&mut sample))
                        .map_err(|e| e.message())?;
                }
                if let Some(s) = sample {
                    unsafe {
                        let buf = s.ConvertToContiguousBuffer().map_err(|e| e.message())?;
                        let mut p: *mut u8 = std::ptr::null_mut();
                        let mut len = 0u32;
                        buf.Lock(&mut p, None, Some(&mut len))
                            .map_err(|e| e.message())?;
                        let n = len as usize / 4;
                        let mut v = vec![0f32; n];
                        std::ptr::copy_nonoverlapping(p, v.as_mut_ptr() as *mut u8, n * 4);
                        let _ = buf.Unlock();
                        return Ok(Some(v));
                    }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return Ok(None);
                }
                if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                    return Err("Lesefehler".into());
                }
            }
        }
    }

    /// Spielt gerade eine andere Anwendung Ton ab? (aktive Audio-Sitzungen fremder Prozesse,
    /// ohne Systemklänge)
    fn others_playing(mgr: &IAudioSessionManager2) -> bool {
        let own = std::process::id();
        unsafe {
            let Ok(en) = mgr.GetSessionEnumerator() else {
                return false;
            };
            let n = en.GetCount().unwrap_or(0);
            for i in 0..n {
                let Ok(s) = en.GetSession(i) else { continue };
                if s.GetState().ok() != Some(AudioSessionStateActive) {
                    continue;
                }
                let Ok(s2) = s.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if s2.IsSystemSoundsSession().0 == 0 {
                    continue; // S_OK heißt: Systemklänge
                }
                match s2.GetProcessId() {
                    Ok(pid) if pid != own && pid != 0 => return true,
                    _ => {}
                }
            }
        }
        false
    }

    pub fn run(path: &Path, gain: f32, stop: &AtomicBool) -> Result<(), String> {
        let mut rd = open(path)?;
        unsafe {
            let en: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.message())?;
            let dev = en
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|_| "kein Lautsprecher".to_string())?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).map_err(|e| e.message())?;
            let mgr: Option<IAudioSessionManager2> = dev.Activate(CLSCTX_ALL, None).ok();
            let ch = rd.channels;
            let fmt = WAVEFORMATEX {
                wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                nChannels: ch,
                nSamplesPerSec: rd.rate,
                nAvgBytesPerSec: rd.rate * ch as u32 * 4,
                nBlockAlign: ch * 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            // Windows wandelt Abtastrate und Kanäle selbst in das Format des Geräts um.
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000, // 200 ms Puffer
                    0,
                    &fmt,
                    None,
                )
                .map_err(|e| e.message())?;
            let size = client.GetBufferSize().map_err(|e| e.message())?;
            let render: IAudioRenderClient = client.GetService().map_err(|e| e.message())?;
            client.Start().map_err(|e| e.message())?;

            let mut pending: Vec<f32> = Vec::new();
            let mut pos = 0usize;
            let mut others = false;
            let mut next_check = Instant::now();
            let mut level_now = 0f32;
            let mut empty_loops = 0;
            while !stop.load(Ordering::Relaxed) {
                if let Some(m) = &mgr
                    && Instant::now() >= next_check
                {
                    others = MUTE_OTHERS.load(Ordering::Relaxed) && others_playing(m);
                    next_check = Instant::now() + Duration::from_millis(500);
                }
                let target = level(others) * gain;
                let padding = client.GetCurrentPadding().unwrap_or(size);
                let free = size.saturating_sub(padding) as usize;
                if free == 0 {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                let buf = render.GetBuffer(free as u32).map_err(|e| e.message())?;
                let out = std::slice::from_raw_parts_mut(buf as *mut f32, free * ch as usize);
                let mut written = 0usize;
                while written < out.len() {
                    if pos >= pending.len() {
                        match rd.read()? {
                            Some(v) => {
                                pending = v;
                                pos = 0;
                                empty_loops = 0;
                            }
                            None => {
                                // Ende: von vorn (leere Datei nicht endlos neu öffnen)
                                empty_loops += 1;
                                if empty_loops > 3 {
                                    return Err("keine Tonspur".into());
                                }
                                rd = open(path)?;
                                continue;
                            }
                        }
                    }
                    let n = (pending.len() - pos).min(out.len() - written);
                    for k in 0..n {
                        // Lautstärke weich nachführen, damit Wechsel nicht knacken.
                        level_now += (target - level_now) * 0.0005;
                        out[written + k] = pending[pos + k] * level_now;
                    }
                    written += n;
                    pos += n;
                }
                render
                    .ReleaseBuffer(free as u32, 0)
                    .map_err(|e| e.message())?;
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = client.Stop();
        }
        Ok(())
    }
}
