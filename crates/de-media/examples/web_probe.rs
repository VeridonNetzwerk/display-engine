// SPDX-License-Identifier: GPL-3.0-or-later
//! Probiert den Browser-Helfer aus: `cargo run -p de-media --example web_probe -- <html-datei>`.
//! Startet sich selbst als Helfer (ohne Adminrechte) und holt drei Bilder.

use de_media::FrameSource;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    #[cfg(windows)]
    if let Some(i) = args.iter().position(|a| a == "--web-helper") {
        let pipe = args.get(i + 1).map(String::as_str).unwrap_or("");
        std::process::exit(de_media::web_helper::helper_main(pipe));
    }
    let Some(page) = args.get(1) else {
        eprintln!("Aufruf: web_probe <html-datei oder adresse>");
        std::process::exit(2);
    };
    // SAFETY: einziger Thread zu diesem Zeitpunkt.
    unsafe { std::env::set_var("DISPLAY_ENGINE_WEB_HELPER", "1") };
    let t = Instant::now();
    let mut src = match de_media::web::WebSource::open(page, (640, 160), Duration::from_millis(200))
    {
        Ok(s) => s,
        Err(e) => {
            eprintln!("open: {e}");
            std::process::exit(1);
        }
    };
    println!("gestartet nach {:?}", t.elapsed());
    for i in 0..3 {
        match src.next_frame() {
            Ok(f) => println!(
                "Bild {i}: {}x{} nach {:?}, Pixel(320,80) = {:?}",
                f.image.width(),
                f.image.height(),
                t.elapsed(),
                f.image.get_pixel(320, 80)
            ),
            Err(e) => {
                println!("Fehler: {e}");
                std::process::exit(1);
            }
        }
    }
}
