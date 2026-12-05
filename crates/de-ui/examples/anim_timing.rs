// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeitaufteilung je Animationsbild: Dekodieren, Einpassen, JPEG.
//! `cargo run --release -p de-ui --example anim_timing -- <video|gif> [bilder]`

use de_devices::catalog::Catalog;
use de_devices::turzx::encode;
use de_render::{Placement, Rotation, compose};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = std::path::PathBuf::from(a.first().expect("Datei angeben"));
    let n: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(100);
    let model = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let p = Placement {
        rotation: Rotation::R90,
        ..Placement::default()
    };
    let mut src = de_media::open(&path).expect("öffnen");
    let (mut td, mut tc, mut tj) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    for _ in 0..n {
        let t = Instant::now();
        let f = src.next_frame().expect("Bild");
        td += t.elapsed();
        let t = Instant::now();
        let frame = compose(&f.image, model.framebuffer, model.visible, &p);
        tc += t.elapsed();
        let t = Instant::now();
        let w = encode::jpeg_width(model.jpeg_width, model.framebuffer.width);
        let _ = encode::jpeg(&frame, w).unwrap();
        tj += t.elapsed();
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / n as f64;
    // Wie in der App: Dekodieren + Einpassen im Hintergrund, JPEG im Vordergrund.
    use de_ui::engine::Animation;
    let mut anim = de_ui::anim::MediaAnimation::new(
        de_ui::anim::Source::File(path.clone()),
        de_ui::anim::Layers::new(model.clone(), p, None),
    );
    let t = Instant::now();
    for _ in 0..n {
        let (frame, _) = anim.next().expect("Bild");
        let w = encode::jpeg_width(model.jpeg_width, model.framebuffer.width);
        let _ = encode::jpeg(&frame, w).unwrap();
    }
    println!(
        "App-Weg (parallel, ohne USB): {:.1} Bilder/s",
        n as f64 / t.elapsed().as_secs_f64()
    );
    println!(
        "je Bild: dekodieren {:.1} ms · einpassen {:.1} ms · JPEG {:.1} ms · zusammen {:.1} ms",
        ms(td),
        ms(tc),
        ms(tj),
        ms(td + tc + tj)
    );
}
