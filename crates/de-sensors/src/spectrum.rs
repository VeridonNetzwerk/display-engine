// SPDX-License-Identifier: GPL-3.0-or-later
//! Pegel je Tonhöhe von dem, was gerade über die Lautsprecher läuft (WASAPI-Loopback). Die Töne
//! werden nur zu Pegeln verrechnet, nichts wird gespeichert. Läuft nur, solange ein Theme fragt.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// So viele Bänder liefert [`levels`].
pub const BANDS: usize = 64;
const SIZE: usize = 2048;
const IDLE: Duration = Duration::from_secs(3);

struct State {
    levels: [f32; BANDS],
    wanted: Option<Instant>,
    running: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    levels: [0.0; BANDS],
    wanted: None,
    running: false,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Pegel 0..1 von tief nach hoch. Startet bei Bedarf die Aufnahme; der erste Aufruf ist still.
pub fn levels() -> [f32; BANDS] {
    let mut s = state();
    s.wanted = Some(Instant::now());
    if !s.running {
        s.running = start();
    }
    s.levels
}

/// Schnelle Fourier-Transformation (Länge eine Zweierpotenz).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let a = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (a * k as f32).sin_cos();
                let (p, q) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[q] * c - im[q] * s, re[q] * s + im[q] * c);
                (re[q], im[q]) = (re[p] - tr, im[p] - ti);
                re[p] += tr;
                im[p] += ti;
            }
        }
        len *= 2;
    }
}

/// Bänder (logarithmisch 40 Hz bis 16 kHz) aus den letzten `SIZE` Abtastwerten.
fn bands(samples: &[f32], rate: f32) -> [f32; BANDS] {
    let n = samples.len().next_power_of_two() / 2 * 2;
    let mut re = vec![0.0f32; n];
    let mut im = vec![0.0f32; n];
    for (i, v) in samples.iter().take(n).enumerate() {
        // Hann-Fenster gegen Verschmieren.
        re[i] = v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos());
    }
    fft(&mut re, &mut im);
    let (lo, hi) = (40.0f32, 16_000.0f32.min(rate / 2.0));
    let bin = |f: f32| ((f * n as f32 / rate) as usize).clamp(1, n / 2 - 1);
    std::array::from_fn(|b| {
        let a = bin(lo * (hi / lo).powf(b as f32 / BANDS as f32));
        let z = bin(lo * (hi / lo).powf((b + 1) as f32 / BANDS as f32)).max(a + 1);
        let peak = (a..z)
            .map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() * 4.0 / n as f32)
            .fold(0.0f32, f32::max);
        // -60 dB .. 0 dB auf 0 .. 1
        ((20.0 * peak.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0)
    })
}

#[cfg(not(windows))]
fn start() -> bool {
    false
}

#[cfg(windows)]
fn start() -> bool {
    std::thread::Builder::new()
        .name("spectrum".into())
        .spawn(|| {
            loop {
                // Endet die Aufnahme (Gerätewechsel, Fehler), neu öffnen, solange gefragt wird.
                let _ = capture();
                let mut s = state();
                s.levels = [0.0; BANDS];
                if s.wanted.is_none_or(|t| t.elapsed() > IDLE) {
                    s.running = false;
                    return;
                }
                drop(s);
                std::thread::sleep(Duration::from_millis(500));
            }
        })
        .is_ok()
}

#[cfg(windows)]
fn capture() -> windows::core::Result<()> {
    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, IAudioCaptureClient, IAudioClient,
        IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (channels, rate, bits) = {
            let f = *format;
            (
                f.nChannels as usize,
                f.nSamplesPerSec as f32,
                f.wBitsPerSample,
            )
        };
        let init = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            2_000_000,
            0,
            format,
            None,
        );
        CoTaskMemFree(Some(format as *const _));
        init?;
        // Das Mischformat von Windows ist 32-Bit-Gleitkomma.
        if bits != 32 || channels == 0 {
            return Err(windows::core::Error::empty());
        }
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut ring = std::collections::VecDeque::from(vec![0.0f32; SIZE]);
        let mut silent = Instant::now();
        let opened = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(30));
            while cap.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                // Bit 1: Stille.
                let quiet = flags & 2 != 0;
                let all =
                    std::slice::from_raw_parts(data as *const f32, frames as usize * channels);
                for frame in all.chunks(channels) {
                    let v = if quiet {
                        0.0
                    } else {
                        frame.iter().sum::<f32>() / channels as f32
                    };
                    ring.pop_front();
                    ring.push_back(v);
                }
                cap.ReleaseBuffer(frames)?;
                silent = Instant::now();
            }
            // Ohne Ton liefert Windows keine Pakete.
            if silent.elapsed() > Duration::from_millis(150) {
                ring.iter_mut().for_each(|v| *v = 0.0);
            }
            let new = bands(ring.make_contiguous(), rate);
            let mut s = state();
            for (old, new) in s.levels.iter_mut().zip(new) {
                // Schnell hoch, sanft runter.
                *old = new.max(*old - 0.06);
            }
            if s.wanted.is_none_or(|t| t.elapsed() > IDLE) {
                break;
            }
            drop(s);
            // Nach einer Weile neu öffnen: So folgt die Anzeige einem gewechselten Ausgabegerät.
            if opened.elapsed() > Duration::from_secs(20) && silent.elapsed() > IDLE {
                break;
            }
        }
        client.Stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lands_in_its_band() {
        let tone: Vec<f32> = (0..SIZE)
            .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin())
            .collect();
        let b = bands(&tone, 48_000.0);
        let top = (0..BANDS).max_by(|a, c| b[*a].total_cmp(&b[*c])).unwrap();
        // 1 kHz liegt bei log(25)/log(400) ≈ 54 % der Bänder.
        assert!((31..=38).contains(&top), "{top}");
        assert!(b[top] > 0.8);
        assert_eq!(bands(&[0.0; SIZE], 48_000.0), [0.0; BANDS]);
    }

    /// Von Hand: Aufnahme öffnen, ein paar Sekunden messen.
    #[test]
    #[ignore]
    fn live() {
        levels();
        std::thread::sleep(Duration::from_secs(1));
        let l = levels();
        println!(
            "lautestes Band {:.2}",
            l.iter().fold(0.0f32, |a, b| a.max(*b))
        );
        #[cfg(windows)]
        assert!(capture_opens());
    }

    #[cfg(windows)]
    fn capture_opens() -> bool {
        state().wanted = None;
        capture().is_ok()
    }
}
