// SPDX-License-Identifier: GPL-3.0-or-later
//! Writes a test video (H.264/MP4) with changing colors, for measuring and trying things out.
//!
//! `cargo run -p de-media --example make_test_video -- <file.mp4> [width height fps seconds]`

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = a.first() else {
        eprintln!("Aufruf: make_test_video <datei.mp4> [breite höhe fps sekunden]");
        std::process::exit(2);
    };
    let num = |i: usize, d: u32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (w, h, fps, secs) = (num(1, 1920), num(2, 1080), num(3, 30), num(4, 10));
    let colors: Vec<[u8; 3]> = (0..fps * secs)
        .map(|i| {
            let t = i as f32 / (fps * secs) as f32 * std::f32::consts::TAU;
            let c = |o: f32| ((t + o).sin() * 110.0 + 128.0) as u8;
            [c(0.0), c(2.1), c(4.2)]
        })
        .collect();
    #[cfg(windows)]
    match de_media::video::write_test_video(std::path::Path::new(path), w, h, fps, &colors) {
        Ok(()) => println!("{path}: {w}×{h}, {fps} fps, {secs} s"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (w, h, colors);
        eprintln!("Nur unter Windows.");
    }
}
