// SPDX-License-Identifier: GPL-3.0-or-later
//! `bench`: rendert im Takt auf ein virtuelles Display und misst den eigenen Prozess.
//!
//! CPU-% ist der Anteil am **ganzen PC**: CPU-Zeit / (Wandzeit × logische Kerne).
//! Gerendert wird bei jedem Takt neu (schlechtester Fall; die Engine rendert später nur
//! bei Änderungen).

use crate::cli::BenchArgs;
use crate::errors::{AppError, AppResult};
use crate::{find_model, load_image};
use de_devices::display::Display;
use de_devices::turzx::encode;
use de_devices::virtual_display::VirtualDisplay;
use de_render::{Placement, compose};
use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Serialize)]
struct Report {
    model: String,
    animated: bool,
    encode: bool,
    fps: u32,
    seconds: f64,
    frames: u64,
    private_mb_avg: f64,
    private_mb_max: f64,
    cpu_percent_avg: f64,
    cpu_percent_of_one_core: f64,
    logical_cores: usize,
}

pub fn run(args: BenchArgs) -> AppResult<()> {
    let model = find_model(&args.target.model)?;
    let animated = matches!(
        de_media::kind_of(&args.image),
        Some(de_media::MediaKind::Gif | de_media::MediaKind::Video)
    );
    let mut source = if animated {
        Some(de_media::open(&args.image).map_err(|e| AppError::Runtime(e.to_string()))?)
    } else {
        None
    };
    let src = if animated {
        image::RgbaImage::new(1, 1)
    } else {
        load_image(&args.image)?
    };
    if args.seconds == 0 {
        return Err(AppError::Usage("--seconds muss mindestens 1 sein.".into()));
    }
    let mut display = VirtualDisplay::new(model.clone());
    let p = Placement::default();
    let tick = Duration::from_secs_f64(1.0 / args.fps as f64);
    let mut render = |display: &mut VirtualDisplay| -> AppResult<()> {
        let frame = match source.as_mut() {
            Some(s) => {
                let f = s
                    .next_frame()
                    .map_err(|e| AppError::Runtime(e.to_string()))?;
                compose(&f.image, model.framebuffer, model.visible, &p)
            }
            None => compose(&src, model.framebuffer, model.visible, &p),
        };
        if animated && args.encode {
            // Animationen gehen immer als JPEG (wie `show_frame`).
            let w = encode::jpeg_width(model.jpeg_width, model.framebuffer.width);
            encode::jpeg(&frame, w).map_err(|e| AppError::Runtime(e.to_string()))?;
        } else if args.encode {
            // Gleiche Kodierung wie beim Senden an ein TURZX-Display.
            let png = encode::png_rgba(&frame).map_err(|e| AppError::Runtime(e.to_string()))?;
            if png.len() > encode::MAX_PAYLOAD {
                let w = encode::jpeg_width(model.jpeg_width, model.framebuffer.width);
                encode::jpeg(&frame, w).map_err(|e| AppError::Runtime(e.to_string()))?;
            }
        }
        display
            .show(&frame)
            .map_err(|e| AppError::Runtime(e.to_string()))
    };

    let warm_end = Instant::now() + Duration::from_secs(args.warmup);
    let mut next = Instant::now();
    while Instant::now() < warm_end {
        render(&mut display)?;
        next += tick;
        sleep_until(next);
    }

    let cpu0 = proc::cpu_time()?;
    let t0 = Instant::now();
    let end = t0 + Duration::from_secs(args.seconds);
    let (mut mem_sum, mut mem_max, mut samples, mut frames) = (0f64, 0f64, 0u64, 0u64);
    let mut next = Instant::now();
    while Instant::now() < end {
        render(&mut display)?;
        frames += 1;
        let mb = proc::private_bytes()? as f64 / (1024.0 * 1024.0);
        mem_sum += mb;
        mem_max = mem_max.max(mb);
        samples += 1;
        next += tick;
        sleep_until(next);
    }
    let wall = t0.elapsed().as_secs_f64();
    let cpu = (proc::cpu_time()? - cpu0).as_secs_f64();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let report = Report {
        model: model.id.clone(),
        animated,
        encode: args.encode,
        fps: args.fps,
        seconds: wall,
        frames,
        private_mb_avg: mem_sum / samples.max(1) as f64,
        private_mb_max: mem_max,
        cpu_percent_avg: 100.0 * cpu / (wall * cores as f64),
        cpu_percent_of_one_core: 100.0 * cpu / wall,
        logical_cores: cores,
    };
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| AppError::Runtime(e.to_string()))?
        );
    } else {
        println!(
            "Messung: {} · {} fps · {:.1} s · {} Bilder",
            report.model, report.fps, report.seconds, report.frames
        );
        println!(
            "RAM (privat):  Ø {:.1} MB, max {:.1} MB",
            report.private_mb_avg, report.private_mb_max
        );
        println!(
            "CPU:           Ø {:.3} % des PCs ({:.2} % eines Kerns, {} logische Kerne)",
            report.cpu_percent_avg, report.cpu_percent_of_one_core, report.logical_cores
        );
    }
    Ok(())
}

fn sleep_until(t: Instant) {
    let now = Instant::now();
    if t > now {
        std::thread::sleep(t - now);
    }
}

#[cfg(windows)]
mod proc {
    use crate::errors::{AppError, AppResult};
    use std::time::Duration;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    pub fn private_bytes() -> AppResult<u64> {
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: Zeiger auf eine korrekt große Struktur, Pseudo-Handle des eigenen Prozesses.
        unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )
        }
        .map_err(|e| AppError::Runtime(format!("Speicherwerte nicht lesbar: {e}")))?;
        Ok(c.PrivateUsage as u64)
    }

    pub fn cpu_time() -> AppResult<Duration> {
        let (mut a, mut b, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: gültige Ausgabezeiger, Pseudo-Handle des eigenen Prozesses.
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) }
            .map_err(|e| AppError::Runtime(format!("CPU-Zeit nicht lesbar: {e}")))?;
        let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        Ok(Duration::from_nanos((t(k) + t(u)) * 100))
    }
}

#[cfg(not(windows))]
mod proc {
    use crate::errors::{AppError, AppResult};
    use std::time::Duration;
    pub fn private_bytes() -> AppResult<u64> {
        Err(AppError::Runtime(
            "`bench` gibt es nur unter Windows.".into(),
        ))
    }
    pub fn cpu_time() -> AppResult<Duration> {
        Err(AppError::Runtime(
            "`bench` gibt es nur unter Windows.".into(),
        ))
    }
}
