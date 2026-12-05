// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeitaufteilung je Bild eines Themes (ohne USB): Theme zeichnen, einpassen, JPEG.
//! `cargo run --release -p de-ui --example theme_timing -- <theme.detheme> [bilder]`

use de_devices::catalog::Catalog;
use de_devices::turzx::encode;
use de_media::FrameSource;
use de_render::{Placement, compose};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = std::path::PathBuf::from(a.first().expect("Datei angeben"));
    let n: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let model = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let mut src = de_ui::theme_src::ThemeSource::open(&path, &Default::default()).expect("öffnen");
    let first = src.next_frame().expect("Bild");
    let dims = first.image.dimensions();
    let p = Placement {
        rotation: de_render::rotation_for(model.framebuffer, Some(dims)),
        ..Placement::default()
    };
    println!("Theme {dims:?}, Verzögerung {:?}", first.delay);
    split(&path, n);
    let (mut tr, mut tc, mut tj) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    for _ in 0..n {
        let t = Instant::now();
        let f = src.next_frame().expect("Bild");
        tr += t.elapsed();
        let t = Instant::now();
        let frame = compose(&f.image, model.framebuffer, model.visible, &p);
        tc += t.elapsed();
        let t = Instant::now();
        let w = encode::jpeg_width(model.jpeg_width, model.framebuffer.width);
        let _ = encode::jpeg(&frame, w).unwrap();
        tj += t.elapsed();
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / n as f64;
    println!(
        "je Bild: Theme {:.1} ms · einpassen {:.1} ms · JPEG {:.1} ms · zusammen {:.1} ms",
        ms(tr),
        ms(tc),
        ms(tj),
        ms(tr + tc + tj)
    );
}

/// Aufteilung innerhalb des Themes: Video holen, zeichnen.
#[allow(dead_code)]
fn split(path: &std::path::Path, n: u32) {
    let pkg = de_theme::Package::load(path).unwrap();
    let mut r = de_theme::Renderer::new(pkg, true);
    let mut v = de_ui::theme_video::VideoLayers::open(&r);
    let vals = de_sensors::Readings::new();
    let now = de_theme::clock::now();
    let start = Instant::now();
    let (mut tv, mut td) = (Duration::ZERO, Duration::ZERO);
    for i in 0..n {
        let t = Instant::now();
        v.update(&mut r, Duration::from_millis(33 * i as u64 + 1));
        tv += t.elapsed();
        let t = Instant::now();
        let _ = r.redraw(&vals, &now);
        td += t.elapsed();
    }
    let _ = start;
    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / n as f64;
    println!(
        "im Theme: Video {:.1} ms · zeichnen {:.1} ms",
        ms(tv),
        ms(td)
    );
}
