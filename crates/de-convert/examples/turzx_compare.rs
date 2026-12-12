// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: TURZX-Theme umwandeln und neben das gespeicherte Vorschaubild legen.
//! `cargo run -p de-convert --example turzx_compare -- <datei.turtheme> <ausgabe.png>`

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, out) = (&a[1], &a[2]);
    let bytes = std::fs::read(src).expect("lesen");
    let g = de_convert::nrbf::parse(&bytes).expect("nrbf");
    let root = g.root().unwrap();
    // Felder der Wurzel und Bilder darin
    // Weitere Argumente: Schriftdateien, die nicht installiert sind.
    let extras = de_convert::Extras {
        fonts: a[3..].iter().map(std::path::PathBuf::from).collect(),
        ..Default::default()
    };
    let imp = de_convert::import_with(std::path::Path::new(src), &extras).expect("import");
    let pkg = &imp.package;
    // Mehrere Bilder mit schwankenden Werten, damit Verläufe etwas zeigen.
    let mut r = de_theme::Renderer::new(pkg.clone(), true);
    let base = de_convert::sample_values();
    let mut ours = None;
    for k in 0..60 {
        let mut v = base.clone();
        for x in v.values_mut() {
            *x *= 0.75 + 0.25 * ((k as f64) * 0.45).sin();
        }
        ours = Some(r.render(&v, &de_theme::clock::now()));
    }
    let mut ours = ours.unwrap();
    // DE_CMP_PREVIEW=1: dieselben Werte wie im Vorschaubild der Hersteller-App (lauter 8er,
    // 12:00, Samstag der 31.), damit beide Bilder pixelgenau vergleichbar sind.
    if std::env::var_os("DE_CMP_PREVIEW").is_some() {
        let mut v = base.clone();
        for (k, x) in [
            ("cpu.temp", 88.0),
            ("gpu.temp", 88.0),
            ("cpu.clock", 4800.0),
            ("gpu.clock", 1888.0),
            ("gpu.fan.rpm", 1888.0),
            ("cpu.fan", 1888.0),
            ("audio.volume", 100.0),
            ("cpu.load", 0.0),
            ("gpu.load", 0.0),
        ] {
            v.insert(k.into(), x);
        }
        for n in 1..=8 {
            v.insert(format!("board.fan.{n}"), 1888.0);
        }
        for n in 0..8 {
            v.insert(format!("drive.{n}.temp"), 88.0);
        }
        let t = de_theme::clock::LocalTime {
            year: 2022,
            month: 12,
            day: 31,
            weekday: 6,
            hour: 12,
            minute: 0,
            second: 0,
        };
        let mut r = de_theme::Renderer::new(pkg.clone(), true);
        // DE_CMP_SCALE=2: so groß zeichnen wie der Editor (danach zurück auf Leinwandgröße)
        if let Some(sc) = std::env::var("DE_CMP_SCALE")
            .ok()
            .and_then(|s| s.parse().ok())
        {
            r.set_scale(sc);
        }
        ours = r.render(&v, &t);
        if ours.dimensions() != r.size() {
            let (w, h) = r.size();
            ours = image::imageops::resize(&ours, w, h, image::imageops::FilterType::Triangle);
        }
    }
    let mut stored = None;
    for k in ["themePic"] {
        if let Some(b) = g
            .obj(root, k)
            .and_then(|o| g.bitmap(o, "Data"))
            .or_else(|| g.bitmap(root, k))
        {
            if let Ok(i) = image::load_from_memory(b) {
                println!("gespeichertes Bild: {k} {}x{}", i.width(), i.height());
                stored = Some(i.to_rgba8());
                break;
            }
        }
    }
    let (w, h) = ours.dimensions();
    let mut canvas = image::RgbaImage::from_pixel(w * 2 + 8, h, image::Rgba([255, 0, 255, 255]));
    image::imageops::overlay(&mut canvas, &ours, 0, 0);
    if let Some(s) = stored {
        let s = image::imageops::resize(&s, w, h, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut canvas, &s, (w + 8) as i64, 0);
        s.save(format!("{out}.orig.png")).ok();
    }
    canvas.save(out).expect("speichern");
    ours.save(format!("{out}.ours.png")).ok();
    println!("{}", imp.report.to_text(true));
}
