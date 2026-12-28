// SPDX-License-Identifier: GPL-3.0-or-later
//! Level per pitch of what is currently playing through the speakers (WASAPI loopback). The tones
//! are only converted into levels, nothing is stored. Runs only while a theme is asking.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// That many bands are returned by [`levels`].
pub const BANDS: usize = 64;
/// Length of the transform (resolution of the pitches).
const SIZE: usize = 2048;
/// That many samples are taken in (21 ms at 48 kHz). More would be sluggish: a beat only counts
/// fully once it lies in the middle of the window.
const WINDOW: usize = 1024;
const IDLE: Duration = Duration::from_secs(3);

struct State {
    levels: [f32; BANDS],
    raw: [f32; BANDS],
    wanted: Option<Instant>,
    running: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    levels: [0.0; BANDS],
    raw: [0.0; BANDS],
    wanted: None,
    running: false,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Level 0..1 from low to high. Starts the capture on demand; the first call is silent.
pub fn levels() -> [f32; BANDS] {
    let s = wake();
    s.levels
}

/// Like [`levels`], but without the gentle fall-off: exactly what is sounding right now.
pub fn raw_levels() -> [f32; BANDS] {
    let s = wake();
    s.raw
}

/// Keep the capture alive (and start it on demand).
fn wake() -> std::sync::MutexGuard<'static, State> {
    let mut s = state();
    s.wanted = Some(Instant::now());
    if !s.running {
        s.running = start();
    }
    s
}

/// Fast Fourier transform (length a power of two).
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

/// Bands (logarithmic 40 Hz to 16 kHz) from the last `SIZE` samples.
fn bands(samples: &[f32], rate: f32) -> [f32; BANDS] {
    // Only the newest values, the rest stays null.
    let n = SIZE;
    let newest = &samples[samples.len().saturating_sub(WINDOW)..];
    let len = newest.len().max(1) as f32;
    let mut re = vec![0.0f32; n];
    let mut im = vec![0.0f32; n];
    for (i, v) in newest.iter().enumerate() {
        // Hann window against smearing.
        re[i] = v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / len).cos());
    }
    fft(&mut re, &mut im);
    let (lo, hi) = (40.0f32, 16_000.0f32.min(rate / 2.0));
    let bin = |f: f32| ((f * n as f32 / rate) as usize).clamp(1, n / 2 - 1);
    std::array::from_fn(|b| {
        let a = bin(lo * (hi / lo).powf(b as f32 / BANDS as f32));
        let z = bin(lo * (hi / lo).powf((b + 1) as f32 / BANDS as f32)).max(a + 1);
        let peak = (a..z)
            .map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt() * 4.0 / len)
            .fold(0.0f32, f32::max);
        // -60 dB .. 0 dB mapped to 0 .. 1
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
                // Ends the capture (device change, error), reopen as long as it is being asked for.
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
        // The Windows mix format is 32-bit floating point.
        if bits != 32 || channels == 0 {
            return Err(windows::core::Error::empty());
        }
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut ring = std::collections::VecDeque::from(vec![0.0f32; SIZE]);
        let mut silent = Instant::now();
        let opened = Instant::now();
        let mut last = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(5));
            while cap.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                // Bit 1: silence.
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
            // Without sound Windows delivers no packets.
            if silent.elapsed() > Duration::from_millis(150) {
                ring.iter_mut().for_each(|v| *v = 0.0);
            }
            let new = bands(ring.make_contiguous(), rate);
            // Fast up, gentle down (by time, not per pass).
            let fall = last.elapsed().as_secs_f32() * 2.5;
            last = Instant::now();
            let mut s = state();
            s.raw = new;
            for (old, new) in s.levels.iter_mut().zip(new) {
                *old = new.max(*old - fall);
            }
            if s.wanted.is_none_or(|t| t.elapsed() > IDLE) {
                break;
            }
            drop(s);
            // Reopen after a while: that way the display follows a changed output device.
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
        // 1 kHz lies at log(25)/log(400) ≈ 54 % of the bands.
        assert!((31..=38).contains(&top), "{top}");
        assert!(b[top] > 0.8);
        // A tone that only started 21 ms ago already registers at full level.
        let mut late = vec![0.0; SIZE - WINDOW];
        late.extend_from_slice(&tone[..WINDOW]);
        assert!(bands(&late, 48_000.0)[top] > 0.8);
        assert_eq!(bands(&[0.0; SIZE], 48_000.0), [0.0; BANDS]);
    }

    /// Manually: open the capture, measure for a few seconds.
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
