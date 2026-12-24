// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: alle fremden Themes unter einem Ordner umwandeln und zum Prüfen ablegen.
//! `cargo run --release -p de-ui --example prepare_themes -- <quelle> <ziel>`
//!
//! `prepare_themes -- --repack <ordner>…` packt geänderte Themes neu.
//!
//! Je Theme entsteht `<ziel>/<nr>/` mit `theme.detheme`, `ours.png` (Werte wie im Vorschaubild
//! der Hersteller-App), `ref.png` (Vorschaubild des Originals, falls vorhanden), `side.png`
//! (links unseres, rechts das Original) und `info.json`. Schriften aus dem ganzen
//! Quellordner werden mitbenutzt.
use std::path::{Path, PathBuf};
use std::time::Duration;

fn walk(d: &Path, out: &mut Vec<PathBuf>) {
    let mut v: Vec<_> = std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            if !p.ends_with("@eaDir") {
                walk(&p, out);
            }
        } else {
            out.push(p);
        }
    }
}

fn preview_values() -> de_sensors::Readings {
    let mut v = de_convert::sample_values();
    for (k, x) in [
        ("cpu.temp", 88.0),
        ("gpu.temp", 88.0),
        ("cpu.clock", 4800.0),
        ("gpu.clock", 1888.0),
        ("gpu.fan.rpm", 1888.0),
        ("cpu.fan", 1888.0),
        ("audio.volume", 100.0),
    ] {
        v.insert(k.into(), x);
    }
    v
}

fn reference(src: &Path, bytes: &[u8]) -> Option<image::RgbaImage> {
    if src.extension().is_some_and(|e| e == "yaml") {
        let p = src.parent()?.join("preview.png");
        return Some(image::open(p).ok()?.to_rgba8());
    }
    let g = de_convert::nrbf::parse(bytes).ok()?;
    let root = g.root()?;
    let b = g
        .obj(root, "themePic")
        .and_then(|o| g.bitmap(o, "Data"))
        .or_else(|| g.bitmap(root, "themePic"))?;
    Some(image::load_from_memory(b).ok()?.to_rgba8())
}

/// Freie Schriften, die nicht verfügbaren am ähnlichsten sehen. Ein `+` heißt: Datei aus dem
/// Quellordner, sonst Familie bei Fontsource.
const SIMILAR: &[(&str, &str)] = &[
    ("alarm clock", "+DS-DIGI.TTF"),
    ("Digital Dismay", "+DS-DIGI.TTF"),
    ("Brush Script MT", "Kaushan Script"),
    ("LEMON MILK", "Montserrat"),
    ("LEMON MILK Bold", "Montserrat"),
    ("Fixedsys Excelsior 3.01", "VT323"),
    ("Fallouty", "Share Tech Mono"),
    ("ROG Fonts", "Orbitron"),
    ("Unispace", "Chakra Petch"),
    ("Mohol Black", "Archivo Black"),
    ("CG Omega", "Barlow"),
    ("Market Deco", "Barlow"),
    ("Zurich BT", "Barlow"),
    ("Adobe Devanagari", "Crimson Text"),
    ("Raavi", "Mukta"),
];

/// Fehlende Schriften: gleichnamig bei Fontsource, sonst eine ähnliche freie.
fn find_missing(
    imp: &de_convert::Imported,
    files: &[PathBuf],
    cache: &Path,
) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for e in &imp.report.entries {
        let mut rest = e.de.as_str();
        while let Some((_, r)) = rest.split_once("Schrift „") {
            let Some((name, r)) = r.split_once('“') else {
                break;
            };
            rest = r;
            if !r.starts_with(" fehlt") || out.iter().any(|(n, _)| n == name) {
                continue;
            }
            let sub = SIMILAR.iter().find(|(n, _)| *n == name).map(|(_, s)| *s);
            let file = match sub {
                Some(s) if s.starts_with('+') => files
                    .iter()
                    .find(|p| {
                        p.file_name()
                            .is_some_and(|n| n.eq_ignore_ascii_case(&s[1..]))
                    })
                    .cloned(),
                _ => {
                    let fam = sub.unwrap_or(name);
                    let mut v = de_ui::webfonts::cached(fam, cache);
                    if v.is_empty() {
                        v = de_ui::webfonts::fetch(fam, cache)
                            .ok()
                            .flatten()
                            .map(|f| f.files)
                            .unwrap_or_default();
                    }
                    de_ui::webfonts::best_for(fam, &v)
                }
            };
            if let Some(f) = file {
                out.push((name.to_string(), f));
            }
        }
    }
    out
}

/// Bild mit den Werten der Vorschaubilder.
fn draw(pkg: &de_theme::Package) -> (image::RgbaImage, de_theme::Renderer) {
    let mut r = de_theme::Renderer::new(pkg.clone(), false);
    let mut videos = de_ui::theme_video::VideoLayers::open(&r);
    videos.update(&mut r, Duration::from_millis(500));
    let t = de_theme::clock::LocalTime {
        year: 2022,
        month: 12,
        day: 31,
        weekday: 6,
        hour: 12,
        minute: 0,
        second: 0,
    };
    let mut v = preview_values();
    for k in 0..60 {
        // Verläufe brauchen etwas Vergangenheit.
        for id in ["cpu.load", "gpu.load", "net.down", "net.up"] {
            let x = 45.0 + 30.0 * ((k as f64) * 0.45).sin();
            let x = if id.starts_with("net") { x * 1.2e4 } else { x };
            v.insert(id.into(), x);
        }
        r.render(&v, &t);
    }
    let img = r.render(&v, &t);
    (img, r)
}

/// Von Hand geänderte `theme.detheme` neu zeichnen und packen.
fn repack(dir: &Path) {
    let file = dir.join("theme.detheme");
    let pkg = de_theme::Package::load(&file).expect("Theme lesen");
    draw(&pkg).0.save(dir.join("ours.png")).expect("speichern");
    let b =
        de_ui::share_pack::package_with_preview(&file, "CC-BY-4.0", None, false).expect("Paket");
    std::fs::write(dir.join("upload.detheme"), b).expect("Paket speichern");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "--repack" {
        a[2..].iter().for_each(|d| repack(Path::new(d)));
        return;
    }
    let (root, out) = (Path::new(&a[1]), Path::new(&a[2]));
    let mut files = Vec::new();
    walk(root, &mut files);
    let ext = |p: &Path| {
        p.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    let extras = de_convert::Extras {
        fonts: files
            .iter()
            .filter(|p| matches!(ext(p).as_str(), "ttf" | "otf" | "ttc"))
            // „GeForce“ zeigen die Vorschaubilder der TURZX-Themes immer fett.
            .filter(|p| p.file_name().is_none_or(|n| n != "GeForce-Light.ttf"))
            .cloned()
            .collect(),
        ..Default::default()
    };
    let (shard, shards) = std::env::var("DE_SHARD")
        .ok()
        .and_then(|s| {
            let (a, b) = s.split_once('/')?;
            Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?.max(1)))
        })
        .unwrap_or((0, 1));
    let mut n = 0;
    for f in &files {
        let e = ext(f);
        let theme = matches!(e.as_str(), "turtheme" | "data")
            || f.file_name().is_some_and(|n| n == "theme.yaml");
        if !theme {
            continue;
        }
        n += 1;
        // Aufteilen auf mehrere Läufe: DE_SHARD=<rest>/<anzahl>
        if n % shards != shard {
            continue;
        }
        let dir = out.join(format!("{n:03}"));
        std::fs::create_dir_all(&dir).expect("Ordner");
        let rel = f.strip_prefix(root).unwrap_or(f).to_string_lossy();
        let mut imp = match de_convert::import_with(f, &extras) {
            Ok(i) => i,
            Err(e) => {
                println!("{n:03} FEHLER {rel}: {}", e.message(true));
                continue;
            }
        };
        let found = find_missing(&imp, &files, &out.join("font-cache"));
        if !found.is_empty() {
            let mut x = extras.clone();
            x.font_for = found.into_iter().collect();
            if let Ok(i) = de_convert::import_with(f, &x) {
                imp = i;
            }
        }
        let bytes = std::fs::read(f).unwrap_or_default();
        let (ours, r) = draw(&imp.package);
        ours.save(dir.join("ours.png")).expect("speichern");
        let refer = reference(f, &bytes);
        let (w, h) = ours.dimensions();
        if let Some(p) = &refer {
            p.save(dir.join("ref.png")).ok();
            let p = image::imageops::resize(p, w, h, image::imageops::FilterType::Triangle);
            // Breite Bilder untereinander, hohe nebeneinander.
            let wide = w > h;
            let (cw, ch) = if wide {
                (w, h * 2 + 12)
            } else {
                (w * 2 + 12, h)
            };
            let mut c = image::RgbaImage::from_pixel(cw, ch, image::Rgba([255, 0, 255, 255]));
            image::imageops::overlay(&mut c, &ours, 0, 0);
            let (x, y) = if wide { (0, h + 12) } else { (w + 12, 0) };
            image::imageops::overlay(&mut c, &p, x as i64, y as i64);
            c.save(dir.join("side.png")).ok();
        }
        imp.package
            .save(&dir.join("theme.detheme"))
            .expect("Theme speichern");
        // Fertig zum Teilen: mit Standbild und Animation wie aus der App.
        match de_ui::share_pack::package_with_preview(
            &dir.join("theme.detheme"),
            "CC-BY-4.0",
            None,
            false,
        ) {
            Ok(b) => std::fs::write(dir.join("upload.detheme"), b).expect("Paket speichern"),
            Err(e) => println!("{n:03} FEHLER Paket: {e}"),
        }
        let entries: Vec<_> = imp
            .report
            .entries
            .iter()
            .filter(|e| !matches!(e.status, de_convert::Status::Taken))
            .map(|e| format!("{:?} {}: {}", e.status, e.element, e.de))
            .collect();
        let assets: Vec<_> = imp
            .package
            .assets
            .iter()
            .map(|(k, b)| (k.clone(), b.len()))
            .collect();
        let info = serde_json::json!({
            "source": rel, "format": imp.format.name(), "width": w, "height": h,
            "name": imp.package.theme.meta.name, "author": imp.package.theme.meta.author,
            "layers": imp.package.theme.layers.len(), "assets": assets,
            "sensors": r.sensors(), "ref": refer.map(|p| [p.width(), p.height()]),
            "report": entries,
        });
        std::fs::write(
            dir.join("info.json"),
            serde_json::to_vec_pretty(&info).unwrap(),
        )
        .expect("Bericht");
        println!("{n:03} {w}x{h} {rel}");
    }
}
