// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeichnet ein Theme einmal mit echten Sensorwerten:
//! `cargo run -p de-theme --example render -- themes/systemmonitor bild.png`

use std::time::Duration;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(out)) = (a.get(1), a.get(2)) else {
        eprintln!("Aufruf: render <theme> <ausgabe.png>");
        std::process::exit(2);
    };
    let pkg = de_theme::Package::load(src.as_ref()).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let mut rd = de_theme::Renderer::new(pkg, true);
    let ids = rd.sensors();
    let mut hub = de_sensors::Hub::new();
    let mut v = hub.read(&ids);
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(300));
        v = hub.read(&ids);
        rd.render(&v, &de_theme::clock::now());
    }
    let t = std::time::Instant::now();
    let img = rd.render(&v, &de_theme::clock::now());
    println!("gezeichnet in {:?}", t.elapsed());
    img.save(out).unwrap();
}
