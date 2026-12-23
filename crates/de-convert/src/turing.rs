// SPDX-License-Identifier: GPL-3.0-or-later
//! Themes von turing-smart-screen-python (`theme.yaml` mit Bildern im selben Ordner).
//!
//! Import: Hintergrund und feste Bilder, feste Texte und die Werte unter `STATS`.
//! Export: alles Feste wird in `background.png` gezeichnet, Werte, Balken, Ringe und
//! Verläufe werden zu `STATS`-Einträgen. Jeder Turing-Wert kann nur einmal vorkommen.

use crate::colors;
use crate::common::{Builder, range_of, value_format};
use crate::report::Report;
use crate::{ConvertError, Imported};
use de_theme::Package;
use de_theme::model::{Align, ClockFormat, Layer, Rect, ValueFormat, parse_color};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use yaml_rust2::{Yaml, YamlLoader};

const MAX_YAML: u64 = 1024 * 1024;
const MAX_FONT: u64 = 32 * 1024 * 1024;

/// Bildschirmgrößen von Turing (hochkant, Breite × Höhe).
const SIZES: &[(&str, u32, u32)] = &[
    ("0.96\"", 80, 160),
    ("2.1\"", 480, 480),
    ("2.8\"", 480, 480),
    ("3.5\"", 320, 480),
    ("4.6\"", 320, 960),
    ("5\"", 480, 800),
    ("5.2\"", 720, 1280),
    ("8\"", 800, 1280),
    ("8.8\"", 480, 1920),
    ("9.2\"", 480, 1920),
    ("12.3\"", 720, 1920),
];

// ---------------------------------------------------------------------------- Import

fn yaml_bool(y: &Yaml) -> Option<bool> {
    match y {
        Yaml::Boolean(b) => Some(*b),
        Yaml::String(s) => match s.to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" => Some(true),
            "false" | "no" | "off" => Some(false),
            _ => None,
        },
        Yaml::Integer(i) => Some(*i != 0),
        _ => None,
    }
}

fn yaml_num(y: &Yaml) -> Option<f64> {
    match y {
        Yaml::Integer(i) => Some(*i as f64),
        Yaml::Real(s) => s.parse().ok(),
        Yaml::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|v: &f64| v.is_finite())
}

fn yaml_str(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        Yaml::Real(s) => Some(s.clone()),
        Yaml::Boolean(b) => Some(if *b { "True" } else { "False" }.into()),
        _ => None,
    }
}

/// Farbe: `"r, g, b"`, `"r, g, b, a"`, `[r, g, b]`, `#rrggbb` oder ein Farbname.
/// Zahlenpaar wie „(5, -3)“, „5, -3“ oder [5, -3].
fn yaml_pair(y: &Yaml) -> Option<(f32, f32)> {
    let parts: Vec<f64> = match y {
        Yaml::String(s) => s
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .split(',')
            .map(|p| p.trim().parse::<f64>().ok())
            .collect::<Option<Vec<_>>>()?,
        Yaml::Array(a) => a.iter().map(yaml_num).collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    match parts[..] {
        [a, b] => Some((a as f32, b as f32)),
        _ => None,
    }
}

fn yaml_color(y: &Yaml) -> Option<[u8; 4]> {
    let parts: Vec<f64> = match y {
        Yaml::String(s) => {
            let t = s.trim();
            if t.starts_with('#') {
                return parse_color(&t.to_ascii_lowercase());
            }
            if t.contains(',') {
                t.split(',')
                    .map(|p| p.trim().parse::<f64>().ok())
                    .collect::<Option<Vec<_>>>()?
            } else {
                return colors::named(t).map(|[r, g, b]| [r, g, b, 255]);
            }
        }
        Yaml::Array(a) => a.iter().map(yaml_num).collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    let c = |i: usize| parts.get(i).map(|v| v.clamp(0.0, 255.0) as u8);
    match parts.len() {
        3 => Some([c(0)?, c(1)?, c(2)?, 255]),
        4 => Some([c(0)?, c(1)?, c(2)?, c(3)?]),
        _ => None,
    }
}

struct Ctx {
    dir: PathBuf,
    fonts_dir: PathBuf,
    b: Builder,
}

impl Ctx {
    fn num(y: &Yaml, k: &str, d: f64) -> f64 {
        yaml_num(&y[k]).unwrap_or(d)
    }

    /// Datei im Theme-Ordner (ohne Ausbruch über `..`).
    fn theme_file(&self, rel: &str) -> Option<PathBuf> {
        inside(&self.dir, rel)
    }

    /// Schrift: Datei aus `res/fonts` ins Theme übernehmen, sonst Familie raten.
    fn font(&mut self, rel: &str, why: &mut Vec<(String, String)>) -> (String, bool) {
        if let Some(p) = inside(&self.fonts_dir, rel)
            && std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() <= MAX_FONT)
            && let Ok(bytes) = std::fs::read(&p)
            && ab_glyph::FontVec::try_from_vec(bytes.clone()).is_ok()
        {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Ok(a) = de_theme::edit::import_asset(&mut self.b.pkg, &name, bytes) {
                return (a, false);
            }
        }
        // Familie aus dem Dateinamen: "roboto-mono/RobotoMono-Bold.ttf" → "Roboto Mono"
        let stem = Path::new(rel)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let base = stem.split('-').next().unwrap_or(&stem);
        let mut fam = String::new();
        for (i, ch) in base.chars().enumerate() {
            if i > 0 && ch.is_uppercase() {
                fam.push(' ');
            }
            fam.push(ch);
        }
        let (f, found) = self.b.font(&fam);
        if found {
            why.push((
                format!("Schriftdatei nicht gefunden, installierte Schrift „{f}“ genutzt"),
                format!("font file not found, using installed font \"{f}\""),
            ));
        } else {
            why.push((
                format!("Schrift „{rel}“ nicht gefunden, Ersatz: Segoe UI"),
                format!("font \"{rel}\" not found, using Segoe UI"),
            ));
        }
        (f, found)
    }
}

/// `rel` relativ zu `base` auflösen und sicherstellen, dass es darin bleibt.
pub(crate) fn inside(base: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim().replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') || rel.contains(':') {
        return None;
    }
    let base = base.canonicalize().ok()?;
    let p = base.join(&rel).canonicalize().ok()?;
    p.starts_with(&base).then_some(p)
}

/// Was ein Pfad unter `STATS` bedeutet.
enum Stat {
    Sensor(&'static str, Option<(&'static str, &'static str)>),
    Clock(ClockFormat, Option<(&'static str, &'static str)>),
    Lost(&'static str, &'static str),
}

const NO_SENSOR: Stat = Stat::Lost(
    "diesen Messwert gibt es in Display Engine nicht",
    "Display Engine has no such sensor",
);
const DRIVE_C: Option<(&str, &str)> = Some(("Laufwerk C: angenommen", "drive C: assumed"));
const UNIT: Option<(&str, &str)> = Some((
    "eigene Einheit statt der des Originals",
    "own unit instead of the original's",
));

/// Pfad ohne das letzte Glied (TEXT, GRAPH, …) auf unseren Sensor abbilden.
fn stat_of(path: &[&str], kind: &str) -> Stat {
    use Stat::*;
    match path {
        ["CPU", "PERCENTAGE", ..] => Sensor("cpu.load", None),
        ["CPU", "FREQUENCY", ..] => Sensor("cpu.clock", UNIT),
        ["CPU", "TEMPERATURE", ..] => Sensor("cpu.temp", None),
        // Wie im Original die Ansteuerung von Mainboard-Lüfter 2 in Prozent
        // (LibreHardwareMonitor „Control #2“).
        ["CPU", "FAN_SPEED", ..] => Sensor(
            "cpu.fan.percent",
            Some((
                "nur Mainboards mit Nuvoton NCT6798D",
                "boards with Nuvoton NCT6798D only",
            )),
        ),
        ["GPU", "PERCENTAGE", ..] => Sensor("gpu.load", None),
        ["GPU", "TEMPERATURE", ..] => Sensor("gpu.temp", None),
        ["GPU", "FREQUENCY", ..] => Sensor("gpu.clock", UNIT),
        ["GPU", "FAN_SPEED", ..] => Sensor("gpu.fan", None),
        ["GPU", "MEMORY_USED", ..] => Sensor("gpu.vram.used", UNIT),
        ["GPU", "MEMORY_PERCENT", ..] => Sensor("gpu.vram.load", None),
        ["GPU", "FPS", ..] => Sensor(
            "game.fps",
            Some((
                "FPS des Spiels im Vordergrund",
                "FPS of the game in the foreground",
            )),
        ),
        ["GPU", "MEMORY_TOTAL", ..] => Sensor("gpu.vram.total", UNIT),
        // Alte Schreibweise: Text = belegter Speicher, Balken/Ring = Prozent.
        ["GPU", "MEMORY", ..] if kind == "TEXT" => Sensor("gpu.vram.used", UNIT),
        ["GPU", "MEMORY", ..] => Sensor("gpu.vram.load", None),
        ["MEMORY", "VIRTUAL", "USED", ..] => Sensor("mem.used", UNIT),
        ["MEMORY", "VIRTUAL", "TOTAL", ..] => Sensor("mem.total", UNIT),
        ["MEMORY", "VIRTUAL", "FREE", ..] => Sensor("mem.free", UNIT),
        ["MEMORY", "VIRTUAL", ..] => Sensor("mem.load", None),
        ["DISK", "USED"] if kind == "TEXT" => Sensor("disk.C.used", DRIVE_C),
        ["DISK", "USED", ..] => Sensor("disk.C.load", DRIVE_C),
        ["DISK", "TOTAL", ..] => Sensor("disk.C.total", DRIVE_C),
        ["DISK", "FREE", ..] => Sensor("disk.C.free", DRIVE_C),
        ["NET", _, "UPLOAD", ..] => Sensor(
            "net.up",
            Some(("Summe aller Netzwerkkarten", "sum of all network adapters")),
        ),
        ["NET", _, "DOWNLOAD", ..] => Sensor(
            "net.down",
            Some(("Summe aller Netzwerkkarten", "sum of all network adapters")),
        ),
        ["UPTIME", ..] => Sensor(
            "uptime",
            Some((
                "Laufzeit im Format von Display Engine",
                "uptime in Display Engine's format",
            )),
        ),
        ["DATE", "HOUR", ..] => Clock(ClockFormat::Time, None),
        ["DATE", "DAY", ..] => Clock(
            ClockFormat::DateShort,
            Some((
                "Datum im Format der Sprache",
                "date in the language's format",
            )),
        ),
        _ => NO_SENSOR,
    }
}

pub fn import(yaml_path: &Path) -> Result<Imported, ConvertError> {
    let meta = std::fs::metadata(yaml_path).map_err(|e| ConvertError::Io(e.to_string()))?;
    if meta.len() > MAX_YAML {
        return Err(ConvertError::TooLarge);
    }
    let text = std::fs::read_to_string(yaml_path).map_err(|e| ConvertError::Io(e.to_string()))?;
    let docs = YamlLoader::load_from_str(&text).map_err(|e| ConvertError::Yaml(e.to_string()))?;
    let y = docs.into_iter().next().ok_or(ConvertError::NotTheme)?;
    if y.as_hash().is_none() {
        return Err(ConvertError::NotTheme);
    }
    if y["STATS"].is_badvalue()
        && y["static_images"].is_badvalue()
        && y["static_text"].is_badvalue()
    {
        return Err(ConvertError::NotTheme);
    }
    let dir = yaml_path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Turing".into());

    // Leinwand aus Bildschirmgröße und Ausrichtung
    let size = yaml_str(&y["display"]["DISPLAY_SIZE"]).unwrap_or_else(|| "3.5\"".into());
    let size = size.trim().trim_end_matches(['"', '\'', '″']).to_string() + "\"";
    let orient = yaml_str(&y["display"]["DISPLAY_ORIENTATION"])
        .unwrap_or_else(|| "portrait".into())
        .to_ascii_lowercase();
    let (pw, ph) = SIZES
        .iter()
        .find(|s| s.0 == size)
        .map(|s| (s.1, s.2))
        .ok_or_else(|| ConvertError::Size(size.clone()))?;
    let (w, h) = if orient.contains("landscape") {
        (ph, pw)
    } else {
        (pw, ph)
    };

    let fonts_dir = dir.join("..").join("..").join("fonts");
    let mut cx = Ctx {
        dir,
        fonts_dir,
        b: Builder::new(w, h, &name),
    };
    cx.b.pkg.theme.meta.tags = vec!["turing".into()];
    if let Some(a) = yaml_str(&y["author"]) {
        cx.b.pkg.theme.meta.author = a.chars().take(80).collect();
    }
    cx.b.report.note(
        "Einheiten wie im Original („45%“, „ 326 G“), Kommazahlen mit deutschem Komma.",
        "Units as in the original (\"45%\", \" 326 G\"), decimals in Display Engine's format.",
    );
    if orient.starts_with("reverse") {
        cx.b.report.note(
            "„Umgedreht“ stellt man in Display Engine am Display ein (Drehung 180°).",
            "\"Reverse\" is a display setting in Display Engine (rotate 180°).",
        );
    }
    // display.DISPLAY_RGB_LED ist die LED-Farbe des Geräts, kein Inhalt des
    // Themes; sie gehört nicht in den Bericht.

    if let Some(h) = y["static_images"].as_hash() {
        for (k, v) in h {
            let key = format!("static_images.{}", yaml_str(k).unwrap_or_default());
            static_image(&mut cx, &key, v);
        }
    }
    if let Some(h) = y["static_text"].as_hash() {
        for (k, v) in h {
            let key = format!("static_text.{}", yaml_str(k).unwrap_or_default());
            static_text(&mut cx, &key, v);
        }
    }
    if let Some(h) = y["STATS"].as_hash() {
        for (k, v) in h {
            let k = yaml_str(k).unwrap_or_default();
            walk(&mut cx, &mut vec![k], v);
        }
    }
    let (pkg, report) = cx.b.finish();
    Ok(Imported {
        package: pkg,
        report,
        format: crate::Format::TuringYaml,
    })
}

fn static_image(cx: &mut Ctx, key: &str, v: &Yaml) {
    let Some(rel) = yaml_str(&v["PATH"]) else {
        cx.b.report.lost(key, "kein Bildpfad", "no image path");
        return;
    };
    let Some(path) = cx.theme_file(&rel) else {
        cx.b.report.lost(
            key,
            "Bild fehlt oder liegt außerhalb des Theme-Ordners",
            "image missing or outside the theme folder",
        );
        return;
    };
    let bytes = match std::fs::metadata(&path) {
        Ok(m) if m.len() <= 32 * 1024 * 1024 => std::fs::read(&path).ok(),
        _ => None,
    };
    let Some(bytes) = bytes else {
        cx.b.report
            .lost(key, "Bild lässt sich nicht lesen", "cannot read the image");
        return;
    };
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let Some((src, iw, ih)) = cx.b.image(&file, &bytes) else {
        cx.b.report.lost(
            key,
            "Bild ist beschädigt oder zu groß",
            "image is damaged or too large",
        );
        return;
    };
    let x = Ctx::num(v, "X", 0.0) as f32;
    let y = Ctx::num(v, "Y", 0.0) as f32;
    let mut w = Ctx::num(v, "WIDTH", 0.0) as f32;
    let mut h = Ctx::num(v, "HEIGHT", 0.0) as f32;
    let mut why = Vec::new();
    if w <= 0.0 || h <= 0.0 {
        (w, h) = (iw as f32, ih as f32);
    } else if (w - iw as f32).abs() > 0.5 || (h - ih as f32).abs() > 0.5 {
        // Turing zieht das Bild auf die Größe; wir zeigen es im Seitenverhältnis.
        if ((w / h) - (iw as f32 / ih as f32)).abs() > 0.01 {
            why.push((
                "Bild wird nicht verzerrt, sondern im Seitenverhältnis gezeigt".into(),
                "image keeps its aspect ratio instead of being stretched".into(),
            ));
        }
    }
    let rect = cx.b.rect(x, y, w, h);
    cx.b.push(Layer::Image {
        rect,
        src,
        cover: false,
    });
    cx.b.result(key, why);
}

/// Textlage aus ANCHOR (`la`, `mm`, `rs`, …): links/mitte/rechts und oben/Mitte/Grundlinie.
/// Schriftmaße in Pixeln bei der Em-Größe `px`: Oberlänge, Unterlänge (negativ) und die
/// Ober- bzw. Unterkante der Zeichen aus `sample` (über/unter der Grundlinie, oben positiv).
/// Ohne eingepackte Schrift: übliche Werte.
fn font_metrics(pkg: &Package, font: &str, px: f32, sample: &str) -> (f32, f32, f32, f32) {
    use ab_glyph::Font;
    let fallback = (0.93 * px, -0.24 * px, 0.72 * px, 0.0);
    let Some(f) = pkg
        .assets
        .get(font)
        .and_then(|d| ab_glyph::FontRef::try_from_slice(d).ok())
    else {
        return fallback;
    };
    let Some(em) = f.units_per_em() else {
        return fallback;
    };
    let k = px / em;
    let (mut top, mut bottom) = (f32::MIN, f32::MAX);
    for c in sample.chars().filter(|c| !c.is_whitespace()) {
        // ab_glyph: bounds.min.y ist die Oberkante, bounds.max.y die Unterkante (Schrifteinheiten, oben positiv)
        if let Some(o) = f.outline(f.glyph_id(c)) {
            top = top.max(o.bounds.min.y);
            bottom = bottom.min(o.bounds.max.y);
        }
    }
    if top == f32::MIN {
        return fallback;
    }
    (
        f.ascent_unscaled() * k,
        f.descent_unscaled() * k,
        top * k,
        bottom * k,
    )
}

/// Lage eines Textes wie bei turing-smart-screen (Pillow-Anker, Vorgabe „lt“: X ist links,
/// Y die Oberkante der Schrift selbst, nicht der Zeile). `sample`: Zeichen, die dort stehen
/// können (für die Oberkante der Schrift).
fn anchored(
    b: &Builder,
    v: &Yaml,
    x: f32,
    y: f32,
    px: f32,
    font: &str,
    sample: &str,
) -> (Rect, Align) {
    let anchor = yaml_str(&v["ANCHOR"]).unwrap_or_else(|| "lt".into());
    let mut c = anchor.chars();
    let align = match c.next() {
        Some('m') => Align::Center,
        Some('r') => Align::Right,
        _ => Align::Left,
    };
    let vert = c.next();
    let line = 1.2;
    let h = px * line;
    let w = Ctx::num(v, "WIDTH", 0.0) as f32;
    let mut hh = Ctx::num(v, "HEIGHT", 0.0) as f32;
    // Mit WIDTH ist X/Y die linke obere Ecke eines Kastens (ohne HEIGHT: FONT_SIZE hoch);
    // der Anker sagt, wo im Kasten der Text sitzt.
    let (x, y) = if w > 0.0 {
        if hh <= 0.0 {
            hh = px;
        }
        let ax = match align {
            Align::Center => x + w / 2.0,
            Align::Right => x + w,
            Align::Left => x,
        };
        let ay = match vert {
            Some('m') => y + hh / 2.0,
            Some('b') | Some('d') => y + hh,
            _ => y,
        };
        (ax, ay)
    } else {
        (x, y)
    };
    let (asc, desc, ink_top, ink_bottom) = font_metrics(&b.pkg, font, px, sample);
    // Grundlinie wie bei Pillow
    let base = match vert {
        Some('a') => y + asc,
        Some('m') => y + (asc + desc) / 2.0,
        Some('s') => y,
        Some('b') => y + ink_bottom,
        Some('d') => y + desc,
        _ => y + ink_top,
    };
    // Unser Renderer setzt die Grundlinie bei oben + (Höhe + Ober- + Unterlänge) / 2.
    let top = base - (h + asc + desc) / 2.0;
    if w > 0.0 {
        let left = match align {
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
            Align::Left => x,
        };
        return (b.rect(left, top, w, h), align);
    }
    (b.text_rect(x, top, px, align, line), align)
}

/// Hinter einem Text malt Turing ein Feld in BACKGROUND_COLOR, wenn kein BACKGROUND_IMAGE da ist.
fn text_box(cx: &mut Ctx, v: &Yaml, rect: Rect, chars: usize, px: f32, align: Align) -> bool {
    if !v["BACKGROUND_IMAGE"].is_badvalue() && !v["BACKGROUND_IMAGE"].is_null() {
        return false;
    }
    let col = yaml_color(&v["BACKGROUND_COLOR"]).unwrap_or([255, 255, 255, 255]);
    let width = (chars as f32 * px * 0.62).max(px) / cx.b.w;
    let x = match align {
        Align::Left => rect.x,
        Align::Center => rect.x + (rect.w - width) / 2.0,
        Align::Right => rect.x + rect.w - width,
    };
    cx.b.push(Layer::Rect {
        // turing-smart-screen nimmt FONT_SIZE als Höhe des Kastens, nicht die Zeilenhöhe.
        rect: Rect {
            x,
            y: rect.y,
            w: width,
            h: rect.h.min(px / cx.b.h),
        },
        color: colors::hex(col),
        radius: 0.0,
    });
    true
}

fn text_style(
    cx: &mut Ctx,
    v: &Yaml,
    why: &mut Vec<(String, String)>,
) -> (de_theme::model::TextStyle, f32) {
    let rel = yaml_str(&v["FONT"]).unwrap_or_else(|| "roboto-mono/RobotoMono-Regular.ttf".into());
    let (font, _) = cx.font(&rel, why);
    let px = Ctx::num(v, "FONT_SIZE", 10.0).max(1.0) as f32;
    let col = yaml_color(&v["FONT_COLOR"]).unwrap_or([0, 0, 0, 255]);
    let bold = rel.to_ascii_lowercase().contains("bold") && !font.starts_with("assets/");
    (
        de_theme::model::TextStyle {
            font,
            bold,
            size: cx.b.size(px),
            color: colors::hex(col),
            align: Align::Left,
            gdi: false,
            gradient: String::new(),
            gradient_dir: 0,
        },
        px,
    )
}

fn static_text(cx: &mut Ctx, key: &str, v: &Yaml) {
    let text = yaml_str(&v["TEXT"]).unwrap_or_default();
    if text.trim().is_empty() {
        cx.b.report.lost(key, "leerer Text", "empty text");
        return;
    }
    text_with(cx, key, v, text, Vec::new());
}

/// Text an der Stelle eines Elements (fester Text oder mit Platzhaltern wie `{weather.condition}`).
fn text_with(cx: &mut Ctx, key: &str, v: &Yaml, text: String, mut why: Vec<(String, String)>) {
    let (mut style, px) = text_style(cx, v, &mut why);
    let (x, y) = (Ctx::num(v, "X", 0.0) as f32, Ctx::num(v, "Y", 0.0) as f32);
    let (rect, align) = anchored(&cx.b, v, x, y, px, &style.font, &text);
    style.align = align;
    if text.contains('\n') {
        why.push((
            "mehrzeilig als eine Zeile".into(),
            "multi-line shown as one line".into(),
        ));
    }
    if text_box(cx, v, rect, text.chars().count(), px, align) {
        why.push((
            "Texthintergrund in geschätzter Größe".into(),
            "text background in estimated size".into(),
        ));
    }
    cx.b.push(Layer::Text { rect, text, style });
    cx.b.result(key, why);
}

const ELEMENT_KEYS: &[&str] = &["TEXT", "GRAPH", "RADIAL", "LINE_GRAPH", "PERCENT_TEXT"];

fn walk(cx: &mut Ctx, path: &mut Vec<String>, v: &Yaml) {
    let Some(h) = v.as_hash() else {
        return;
    };
    // Ein Element: hat X/Y oder steht unter einem der Element-Schlüssel.
    let last = path.last().map(String::as_str).unwrap_or("");
    let is_element = !v["X"].is_badvalue() || ELEMENT_KEYS.contains(&last);
    if is_element && !v["SHOW"].is_badvalue() {
        element(cx, path, v);
        return;
    }
    if is_element && v["SHOW"].is_badvalue() && !v["X"].is_badvalue() {
        // Ohne SHOW zeigt Turing nichts.
        return;
    }
    if path.len() > 6 {
        return;
    }
    for (k, child) in h {
        if let Some(k) = yaml_str(k) {
            path.push(k);
            walk(cx, path, child);
            path.pop();
        }
    }
}

fn element(cx: &mut Ctx, path: &[String], v: &Yaml) {
    if yaml_bool(&v["SHOW"]) != Some(true) {
        return;
    }
    let key = path.join(".");
    let last = path.last().map(String::as_str).unwrap_or("");
    let kind = match last {
        "GRAPH" | "RADIAL" | "LINE_GRAPH" => last,
        _ => "TEXT",
    };
    let parent: Vec<&str> = if ELEMENT_KEYS.contains(&last) {
        path[..path.len() - 1].iter().map(String::as_str).collect()
    } else {
        path.iter().map(String::as_str).collect()
    };
    // Wetter: Display Engine holt es selbst (Ort in den Einstellungen), nur als Text.
    if parent.first() == Some(&"WEATHER") && kind == "TEXT" {
        let why = vec![(
            "Wetter von Display Engine (Ort in den Einstellungen), nicht von OpenWeatherMap".into(),
            "weather from Display Engine (place in the settings), not from OpenWeatherMap".into(),
        )];
        let sensor = match parent.get(1).copied() {
            Some("TEMPERATURE") => Some("weather.temp"),
            Some("TEMPERATURE_FELT") => Some("weather.feels"),
            Some("HUMIDITY") => Some("weather.humidity"),
            _ => None,
        };
        if let Some(s) = sensor {
            let show_unit = yaml_bool(&v["SHOW_UNIT"]).unwrap_or(true);
            sensor_text(cx, &key, v, s, show_unit, why);
            return;
        }
        if parent.get(1) == Some(&"WEATHER_DESCRIPTION") {
            text_with(cx, &key, v, "{weather.condition}".into(), why);
            return;
        }
    }
    if matches!(
        parent.first(),
        Some(&"CUSTOM") | Some(&"WEATHER") | Some(&"PING")
    ) {
        cx.b.report.lost(
            key,
            "eigene Skripte, Wetter und Ping gibt es in Display Engine nicht",
            "custom scripts, weather and ping are not supported",
        );
        return;
    }
    // PERCENT_TEXT zeigt immer den Prozentwert (DISK.USED.TEXT dagegen belegte GB).
    let stat_kind = if last == "PERCENT_TEXT" {
        "PERCENT_TEXT"
    } else {
        kind
    };
    let stat = stat_of(&parent, stat_kind);
    let mut why = Vec::new();
    match stat {
        Stat::Lost(de, en) => {
            cx.b.report.lost(key, de, en);
        }
        Stat::Clock(mut f, r) => {
            if kind != "TEXT" {
                cx.b.report.lost(
                    key,
                    "Uhrzeit als Balken gibt es nicht",
                    "time as a bar is not supported",
                );
                return;
            }
            if let Some((de, en)) = r {
                why.push((de.into(), en.into()));
            }
            let fmt = yaml_str(&v["FORMAT"]).unwrap_or_else(|| "medium".into());
            if parent.get(1) == Some(&"HOUR") {
                f = if fmt == "short" {
                    ClockFormat::Time
                } else {
                    ClockFormat::TimeSeconds
                };
                if !matches!(fmt.as_str(), "short" | "medium") {
                    why.push(("eigenes Uhrzeitformat".into(), "own time format".into()));
                }
            } else if matches!(fmt.as_str(), "long" | "full") {
                f = ClockFormat::DateLong;
            }
            let (mut style, px) = text_style(cx, v, &mut why);
            let (x, y) = (Ctx::num(v, "X", 0.0) as f32, Ctx::num(v, "Y", 0.0) as f32);
            let (rect, align) = anchored(&cx.b, v, x, y, px, &style.font, "0123456789:");
            style.align = align;
            if text_box(cx, v, rect, 10, px, align) {
                why.push((
                    "Texthintergrund in geschätzter Größe".into(),
                    "text background in estimated size".into(),
                ));
            }
            cx.b.push(Layer::Clock {
                rect,
                format: f,
                style,
            });
            cx.b.result(&key, why);
        }
        Stat::Sensor(s, r) => {
            if let Some((de, en)) = r {
                why.push((de.into(), en.into()));
            }
            match kind {
                "TEXT" => {
                    let show_unit = yaml_bool(&v["SHOW_UNIT"]).unwrap_or(true);
                    sensor_text(cx, &key, v, s, show_unit, why);
                }
                "GRAPH" => {
                    let (x, y) = (Ctx::num(v, "X", 0.0) as f32, Ctx::num(v, "Y", 0.0) as f32);
                    let (w, h) = (
                        Ctx::num(v, "WIDTH", 1.0) as f32,
                        Ctx::num(v, "HEIGHT", 1.0) as f32,
                    );
                    let (min, max) = minmax(v, s);
                    let fg = yaml_color(&v["BAR_COLOR"]).unwrap_or([0, 0, 0, 255]);
                    let bg = if has(v, "BACKGROUND_IMAGE") {
                        [0, 0, 0, 0]
                    } else {
                        yaml_color(&v["BACKGROUND_COLOR"]).unwrap_or([255, 255, 255, 255])
                    };
                    if yaml_bool(&v["REVERSE_DIRECTION"]) == Some(true) {
                        why.push((
                            "Füllrichtung umgedreht im Original".into(),
                            "reversed fill in the original".into(),
                        ));
                    }
                    if yaml_bool(&v["BAR_OUTLINE"]) == Some(true) {
                        why.push(("ohne Rahmen".into(), "without outline".into()));
                    }
                    cx.b.push(Layer::Bar {
                        rect: cx.b.rect(x, y, w, h),
                        sensor: s.into(),
                        min,
                        max,
                        color: colors::hex(fg),
                        background: colors::hex(bg),
                        radius: 0.0,
                        vertical: h > w,
                    });
                    cx.b.result(&key, why);
                }
                "RADIAL" => radial(cx, &key, v, s, why),
                _ => {
                    let (x, y) = (Ctx::num(v, "X", 0.0) as f32, Ctx::num(v, "Y", 0.0) as f32);
                    let (w, h) = (
                        Ctx::num(v, "WIDTH", 1.0) as f32,
                        Ctx::num(v, "HEIGHT", 1.0) as f32,
                    );
                    let (min, max) = minmax(v, s);
                    let col = yaml_color(&v["LINE_COLOR"]).unwrap_or([0, 0, 0, 255]);
                    let points = (Ctx::num(v, "HISTORY_SIZE", 10.0) as u32).clamp(2, 3600);
                    if yaml_bool(&v["AUTOSCALE"]) == Some(true) {
                        why.push((
                            "feste statt mitlaufender Skala".into(),
                            "fixed instead of automatic scale".into(),
                        ));
                    }
                    if yaml_bool(&v["AXIS"]) == Some(true) {
                        why.push(("ohne Achsen".into(), "without axes".into()));
                    }
                    why.push(("Linie mit Fläche".into(), "line with area fill".into()));
                    cx.b.push(Layer::Graph {
                        rect: cx.b.rect(x, y, w, h),
                        sensor: s.into(),
                        min,
                        max,
                        color: colors::hex(col),
                        points,
                    });
                    cx.b.result(&key, why);
                }
            }
        }
    }
}

fn has(v: &Yaml, k: &str) -> bool {
    !v[k].is_badvalue() && !v[k].is_null()
}

fn minmax(v: &Yaml, s: &str) -> (f64, f64) {
    let (d0, d1) = range_of(s);
    let min = Ctx::num(v, "MIN_VALUE", if has(v, "MAX_VALUE") { 0.0 } else { d0 });
    let mut max = Ctx::num(
        v,
        "MAX_VALUE",
        if s.ends_with(".load") { 100.0 } else { d1 },
    );
    if max <= min {
        max = min + 1.0;
    }
    // Das Original misst den Takt in GHz (MAX_VALUE: 5.3), wir in MHz.
    if s.ends_with(".clock") && has(v, "MAX_VALUE") {
        return (min * 1000.0, max * 1000.0);
    }
    (min, max)
}

fn sensor_text(
    cx: &mut Ctx,
    key: &str,
    v: &Yaml,
    s: &str,
    show_unit: bool,
    mut why: Vec<(String, String)>,
) {
    let (mut style, px) = text_style(cx, v, &mut why);
    let (x, y) = (Ctx::num(v, "X", 0.0) as f32, Ctx::num(v, "Y", 0.0) as f32);
    let (rect, align) = anchored(&cx.b, v, x, y, px, &style.font, "0123456789%°");
    style.align = align;
    // turing-smart-screen füllt die Zahl links mit Leerzeichen auf (`min_size`) und hängt
    // die Einheit an: „ 42%“. Die Ebene macht das genauso.
    let fx = de_theme::model::Fx {
        pad: turing_pad(key, s, v),
        ..Default::default()
    };
    // Einheit genau wie turing-smart-screen (library/stats.py): direkt an die Zahl gehängt
    // („42%“, „63°C“, „ 2.50 GHz“, „ 8192 M“, „ 326 G“). Mit unserer Schreibweise („42 %“)
    // rückten die Ziffern im rechtsbündigen Feld um ein Zeichen nach links.
    let (format, suffix) = match turing_unit(key, s) {
        Some((f, u)) if show_unit => (f, u.to_string()),
        _ => {
            let (format, exact) = value_format(s, show_unit);
            if !exact {
                why.push(("Einheit wird mitgezeigt".into(), "unit is shown".into()));
            }
            (format, String::new())
        }
    };
    let chars = Ctx::num(v, "MIN_SIZE", 0.0).max(5.0) as usize;
    if text_box(cx, v, rect, chars, px, align) {
        why.push((
            "Texthintergrund in geschätzter Größe".into(),
            "text background in estimated size".into(),
        ));
    }
    cx.b.push_fx(
        Layer::Sensor {
            rect,
            sensor: s.into(),
            format,
            prefix: String::new(),
            suffix,
            style,
        },
        fx,
    );
    cx.b.result(key, why);
}

/// Zahlenformat und Einheit, die turing-smart-screen für diesen Wert anzeigt (aus dessen
/// `library/stats.py`). `None`: keine passende Entsprechung, dann unser übliches Format.
fn turing_unit(key: &str, sensor: &str) -> Option<(ValueFormat, &'static str)> {
    use de_sensors::Unit;
    if key.to_ascii_uppercase().starts_with("WEATHER.") {
        return None;
    }
    match de_sensors::unit_of(sensor)? {
        Unit::Percent => Some((ValueFormat::Value, "%")),
        Unit::Celsius => Some((ValueFormat::Value, "°C")),
        Unit::Mhz => Some((ValueFormat::Ghz, " GHz")),
        Unit::Fps => Some((ValueFormat::Value, " FPS")),
        // Laufwerke in G (Gigabyte), Arbeits- und Grafikspeicher in M (Megabyte)
        // Ganze Gigabyte wie im Original („ 684 G“); mit Nachkommastelle liefen die Werte
        // in engen Zeilen ineinander.
        Unit::Bytes if sensor.starts_with("disk.") => Some((ValueFormat::Gb0, " G")),
        Unit::Bytes => Some((ValueFormat::Mb, " M")),
        _ => None,
    }
}

/// Auf wie viele Zeichen turing-smart-screen die Zahl links mit Leerzeichen auffüllt
/// (`min_size` in dessen `library/stats.py`); ein MIN_SIZE im Theme gilt nur für Texte.
fn turing_pad(key: &str, sensor: &str, v: &Yaml) -> u32 {
    use de_sensors::Unit;
    let k = key.to_ascii_uppercase();
    if k.starts_with("WEATHER.") {
        return 0;
    }
    let pad = match de_sensors::unit_of(sensor) {
        Some(Unit::Percent | Unit::Celsius) => 3,
        Some(Unit::Mhz | Unit::Fps) => 4,
        Some(Unit::Bytes) => 5,
        _ => 0,
    };
    if k.ends_with(".TEXT") || k.ends_with("PERCENT_TEXT") {
        Ctx::num(v, "MIN_SIZE", pad as f64).clamp(0.0, 32.0) as u32
    } else {
        pad
    }
}

fn radial(cx: &mut Ctx, key: &str, v: &Yaml, s: &str, mut why: Vec<(String, String)>) {
    let (xc, yc) = (Ctx::num(v, "X", 0.0) as f32, Ctx::num(v, "Y", 0.0) as f32);
    let r = Ctx::num(v, "RADIUS", 1.0).max(1.0) as f32;
    let bw = Ctx::num(v, "WIDTH", 1.0).clamp(1.0, r as f64) as f32;
    let (min, max) = minmax(v, s);
    let a0 = (Ctx::num(v, "ANGLE_START", 0.0) % 361.0) as f32;
    let a1 = (Ctx::num(v, "ANGLE_END", 360.0) % 361.0) as f32;
    let clockwise = yaml_bool(&v["CLOCKWISE"]).unwrap_or(false);
    let span = |from: f32, to: f32| {
        let d = (to - from).rem_euclid(360.0);
        if d == 0.0 { 360.0 } else { d }
    };
    // Pillow: 0° = 3 Uhr, im Uhrzeigersinn; bei uns 0° = 12 Uhr. Gegen den Uhrzeigersinn
    // füllt der Ring vom Start aus rückwärts (negativer Umfang).
    let (start, sweep) = if clockwise {
        (a0 + 90.0, span(a0, a1))
    } else {
        (a0 + 90.0, -span(a1, a0))
    };
    let steps = Ctx::num(v, "ANGLE_STEPS", 1.0).max(1.0) as u32;
    let round = v["BAR_DECORATION"]
        .as_str()
        .is_some_and(|d| d.trim().eq_ignore_ascii_case("ellipse"));
    let mut fx = de_theme::model::Fx {
        // Pillow zeichnet Bögen mit geraden Enden; „Ellipse“ setzt runde darauf.
        square: !round,
        ..Default::default()
    };
    if steps > 1 && Ctx::num(v, "ANGLE_SEP", 0.0) > 0.0 {
        fx.segments = steps.min(360);
        why.push((
            "Lücken zwischen den Stufen in eigener Breite".into(),
            "gaps between steps in our own width".into(),
        ));
    }
    if has(v, "BAR_DECORATION") && !round {
        why.push(("ohne Verzierung".into(), "without decoration".into()));
    }
    let fg = yaml_color(&v["BAR_COLOR"]).unwrap_or([0, 0, 0, 255]);
    let track = if yaml_bool(&v["DRAW_BAR_BACKGROUND"]) == Some(true) {
        yaml_color(&v["BAR_BACKGROUND_COLOR"]).unwrap_or([0, 0, 0, 255])
    } else {
        [0, 0, 0, 0]
    };
    let rect = cx.b.rect(xc - r, yc - r, 2.0 * r, 2.0 * r);
    if !has(v, "BACKGROUND_IMAGE") {
        let bg = yaml_color(&v["BACKGROUND_COLOR"]).unwrap_or([0, 0, 0, 255]);
        cx.b.push(Layer::Rect {
            rect,
            color: colors::hex(bg),
            radius: 0.0,
        });
    }
    cx.b.push_fx(
        Layer::Ring {
            rect,
            sensor: s.into(),
            min,
            max,
            color: colors::hex(fg),
            background: colors::hex(track),
            thickness: bw / cx.b.h,
            start: start.rem_euclid(360.0),
            sweep,
        },
        fx,
    );
    if yaml_bool(&v["SHOW_TEXT"]) == Some(true) {
        let mut twhy = Vec::new();
        let (mut style, px) = text_style(cx, v, &mut twhy);
        let show_unit = yaml_bool(&v["SHOW_UNIT"]).unwrap_or(true);
        let (format, suffix) = match turing_unit(key, s) {
            Some((f, u)) if show_unit => (f, u.to_string()),
            _ => (value_format(s, show_unit).0, String::new()),
        };
        // Pillow setzt die Schrift (ihre sichtbaren Kanten) mittig in den Ring, verschoben um
        // TEXT_OFFSET. Die Zahl ist links mit Leerzeichen auf MIN_SIZE aufgefüllt; bei Schrift
        // mit fester Breite steht ihr Ende daher fest: rechtsbündig bis dorthin.
        let (ox, oy) = yaml_pair(&v["TEXT_OFFSET"]).unwrap_or((0.0, 0.0));
        let (cxp, cyp) = (xc + ox, yc + oy);
        let (asc, desc, ink_top, ink_bottom) =
            font_metrics(&cx.b.pkg, &style.font, px, "0123456789%");
        let h = px * 1.2;
        let base = cyp + (ink_top + ink_bottom) / 2.0;
        let top = base - (h + asc + desc) / 2.0;
        // Pillow zentriert den aufgefüllten Text samt führender Leerzeichen („ 42%“).
        let pad = turing_pad(key, s, v);
        style.align = Align::Center;
        let rect = cx.b.rect(cxp - r, top, 2.0 * r, h);
        cx.b.push_fx(
            Layer::Sensor {
                rect,
                sensor: s.into(),
                format,
                prefix: String::new(),
                suffix,
                style,
            },
            de_theme::model::Fx {
                pad,
                ..Default::default()
            },
        );
        why.extend(twhy);
    }
    cx.b.result(key, why);
}

// ---------------------------------------------------------------------------- Export

/// Turing-Größe, die am besten zur Leinwand passt: (Name, Breite, Höhe, quer?).
fn target_size(w: u32, h: u32) -> (&'static str, u32, u32, bool) {
    let landscape = w > h;
    let ratio = w.max(h) as f32 / w.min(h).max(1) as f32;
    let mut best = SIZES[3];
    let mut best_d = f32::MAX;
    for s in SIZES {
        let r = s.2 as f32 / s.1 as f32;
        // Erst Seitenverhältnis, dann Größe.
        let d = (r - ratio).abs() * 10_000.0 + (s.2 as f32 - w.max(h) as f32).abs();
        if d < best_d {
            best_d = d;
            best = *s;
        }
    }
    let (tw, th) = if landscape {
        (best.2, best.1)
    } else {
        (best.1, best.2)
    };
    (best.0, tw, th, landscape)
}

/// Wo ein Sensor in Turing steht (Pfad zum Text- bzw. Werte-Knoten).
fn turing_path(sensor: &str, text: bool) -> Option<&'static str> {
    Some(match (sensor, text) {
        ("cpu.load", _) => "CPU.PERCENTAGE",
        ("cpu.clock", _) => "CPU.FREQUENCY",
        ("cpu.temp", _) => "CPU.TEMPERATURE",
        ("gpu.load", _) => "GPU.PERCENTAGE",
        ("gpu.temp", _) => "GPU.TEMPERATURE",
        ("gpu.clock", _) => "GPU.FREQUENCY",
        ("cpu.fan.percent", _) => "CPU.FAN_SPEED",
        ("gpu.fan", _) => "GPU.FAN_SPEED",
        ("gpu.vram.used", true) => "GPU.MEMORY_USED",
        ("gpu.vram.total", true) => "GPU.MEMORY_TOTAL",
        ("gpu.vram.load", _) => "GPU.MEMORY_PERCENT",
        ("game.fps", _) => "GPU.FPS",
        ("mem.load", true) => "MEMORY.VIRTUAL.PERCENT_TEXT",
        ("mem.load", false) => "MEMORY.VIRTUAL",
        ("mem.used", true) => "MEMORY.VIRTUAL.USED",
        ("mem.total", true) => "MEMORY.VIRTUAL.TOTAL",
        ("mem.free", true) => "MEMORY.VIRTUAL.FREE",
        ("disk.C.load", true) => "DISK.USED.PERCENT_TEXT",
        ("disk.C.load", false) => "DISK.USED",
        ("disk.C.used", true) => "DISK.USED.TEXT",
        ("disk.C.total", true) => "DISK.TOTAL.TEXT",
        ("disk.C.free", true) => "DISK.FREE.TEXT",
        ("net.up", true) => "NET.ETH.UPLOAD.TEXT",
        ("net.down", true) => "NET.ETH.DOWNLOAD.TEXT",
        ("uptime", true) => "UPTIME.FORMATTED.TEXT",
        ("weather.temp", true) => "WEATHER.TEMPERATURE",
        ("weather.feels", true) => "WEATHER.TEMPERATURE_FELT",
        ("weather.humidity", true) => "WEATHER.HUMIDITY",
        _ => return None,
    })
}

/// Ein YAML-Knoten zum Schreiben (Reihenfolge bleibt erhalten).
#[derive(Default)]
struct Node {
    keys: Vec<(String, Item)>,
}

enum Item {
    Node(Node),
    Val(String),
}

impl Node {
    fn child(&mut self, path: &str) -> &mut Node {
        let mut n = self;
        for part in path.split('.') {
            let i = match n.keys.iter().position(|(k, _)| k == part) {
                Some(i) => i,
                None => {
                    n.keys.push((part.to_string(), Item::Node(Node::default())));
                    n.keys.len() - 1
                }
            };
            n = match &mut n.keys[i].1 {
                Item::Node(c) => c,
                Item::Val(_) => unreachable!("Wert statt Knoten"),
            };
        }
        n
    }
    fn exists(&self, path: &str) -> bool {
        let mut n = self;
        for part in path.split('.') {
            match n.keys.iter().find(|(k, _)| k == part) {
                Some((_, Item::Node(c))) => n = c,
                Some(_) => return true,
                None => return false,
            }
        }
        true
    }
    fn set(&mut self, k: &str, v: impl Into<String>) {
        self.keys.retain(|(x, _)| x != k);
        self.keys.push((k.to_string(), Item::Val(v.into())));
    }
    fn write(&self, out: &mut String, depth: usize) {
        for (k, v) in &self.keys {
            let pad = "  ".repeat(depth);
            match v {
                Item::Val(s) => {
                    let _ = writeln!(out, "{pad}{k}: {s}");
                }
                Item::Node(n) => {
                    let _ = writeln!(out, "{pad}{k}:");
                    n.write(out, depth + 1);
                }
            }
        }
    }
}

fn q(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\x{:02x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn rgb(c: &str) -> String {
    let c = parse_color(c).unwrap_or([255, 255, 255, 255]);
    format!("{}, {}, {}", c[0], c[1], c[2])
}

fn alpha_lost(c: &str) -> bool {
    parse_color(c).is_some_and(|c| c[3] != 255 && c[3] != 0)
}

fn b(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}

fn n(v: f32) -> String {
    format!("{}", v.round() as i64)
}

/// Schreibt `theme.yaml`, `background.png` und `preview.png` in `dir` (wird angelegt).
/// Eigene Schriften landen im selben Ordner; Turing findet sie über `../themes/<Ordner>/`.
pub fn export(pkg: &Package, dir: &Path) -> Result<Report, ConvertError> {
    let io = |e: std::io::Error| ConvertError::Io(e.to_string());
    let mut report = Report::default();
    let t = &pkg.theme;
    let (size_name, tw, th, landscape) = target_size(t.canvas.width, t.canvas.height);
    let (sx, sy) = (tw as f32, th as f32);
    if (tw, th) != (t.canvas.width, t.canvas.height) {
        report.note(
            &format!(
                "Leinwand {}×{} auf Turing-Größe {size_name} ({tw}×{th}) gestreckt.",
                t.canvas.width, t.canvas.height
            ),
            &format!(
                "Canvas {}×{} stretched to Turing size {size_name} ({tw}×{th}).",
                t.canvas.width, t.canvas.height
            ),
        );
    }
    report.note(
        "Feste Ebenen (Flächen, Bilder, Texte) und die Hintergründe von Balken wurden in background.png gezeichnet.",
        "Fixed layers (shapes, images, texts) and bar tracks were drawn into background.png.",
    );
    report.note(
        "Nicht mit turing-smart-screen-python geprüft: bitte dort ausprobieren.",
        "Not tested with turing-smart-screen-python: please try it there.",
    );
    let dir_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "DisplayEngine".into());

    // Statischen Teil zeichnen: feste Ebenen + Balken-/Ringhintergründe.
    let mut stat = pkg.clone();
    stat.theme.canvas.width = tw;
    stat.theme.canvas.height = th;
    let mut dynamic: Vec<Rect> = Vec::new();
    let mut static_layers = Vec::new();
    // Ringhintergründe werden voll gezeichnet: Wert über dem Maximum.
    let mut full = de_sensors::Readings::new();
    for (i, l) in t.layers.iter().map(|e| &e.layer).enumerate() {
        let label = format!("#{} {}", i + 1, de_theme::edit::kind_of(l));
        let r = de_theme::edit::rect_of(l);
        match l {
            Layer::Rect { .. } | Layer::Image { .. } | Layer::Text { .. } => {
                static_layers.push((l.clone()).into());
                if dynamic.iter().any(|d| overlaps(d, &r)) {
                    report.approx(
                        label,
                        "liegt jetzt unter einem Wert, den es vorher verdeckt hat",
                        "now lies below a value it used to cover",
                    );
                } else {
                    report.taken(label);
                }
            }
            Layer::Bar {
                rect,
                background,
                radius,
                sensor,
                ..
            } => {
                dynamic.push(r);
                if turing_path(sensor, false).is_none() {
                    continue;
                }
                static_layers.push(
                    (Layer::Rect {
                        rect: *rect,
                        color: background.clone(),
                        radius: *radius,
                    })
                    .into(),
                );
            }
            Layer::Ring {
                sensor, background, ..
            } => {
                dynamic.push(r);
                if turing_path(sensor, false).is_none() {
                    continue;
                }
                let mut track = l.clone();
                if let Layer::Ring {
                    color,
                    background: b,
                    ..
                } = &mut track
                {
                    *color = background.clone();
                    *b = "#00000000".into();
                }
                full.insert(sensor.clone(), f64::MAX);
                static_layers.push(track.into());
            }
            _ => dynamic.push(r),
        }
    }
    stat.theme.layers = static_layers;
    let mut r = de_theme::Renderer::new(stat, true);
    let bg = r.render(&full, &de_theme::clock::now());
    std::fs::create_dir_all(dir).map_err(io)?;
    bg.save(dir.join("background.png"))
        .map_err(|e| ConvertError::Io(e.to_string()))?;

    // YAML
    let mut root = Node::default();
    root.set("author", q(&t.meta.author));
    let d = root.child("display");
    d.set("DISPLAY_SIZE", format!("'{size_name}'"));
    d.set(
        "DISPLAY_ORIENTATION",
        if landscape { "landscape" } else { "portrait" },
    );
    let img = root.child("static_images.BACKGROUND");
    img.set("PATH", "background.png");
    img.set("X", "0");
    img.set("Y", "0");
    img.set("WIDTH", tw.to_string());
    img.set("HEIGHT", th.to_string());

    let stats_root = "STATS";
    let mut used: BTreeSet<String> = BTreeSet::new();
    let px = |r: &Rect| (r.x * sx, r.y * sy, r.w * sx, r.h * sy);
    let mut fonts_copied: Vec<(String, String)> = Vec::new();
    for (i, l) in t.layers.iter().map(|e| &e.layer).enumerate() {
        let label = format!("#{} {}", i + 1, de_theme::edit::kind_of(l));
        let mut why: Vec<(&str, &str)> = Vec::new();
        let path = match l {
            Layer::Sensor { sensor, .. } => match turing_path(sensor, true) {
                Some(p) if p.ends_with("TEXT") || p.ends_with("USED") || p.ends_with("TOTAL") => {
                    p.to_string()
                }
                Some(p) => format!("{p}.TEXT"),
                None => {
                    report.lost(
                        label,
                        "diesen Wert kennt Turing nicht",
                        "Turing has no such value",
                    );
                    continue;
                }
            },
            Layer::Bar { sensor, .. }
            | Layer::Ring { sensor, .. }
            | Layer::Graph { sensor, .. } => {
                let k = match l {
                    Layer::Bar { .. } => "GRAPH",
                    Layer::Ring { .. } => "RADIAL",
                    _ => "LINE_GRAPH",
                };
                match turing_path(sensor, false) {
                    Some(p) => format!("{p}.{k}"),
                    None => {
                        report.lost(
                            label,
                            "diesen Wert kann Turing so nicht zeigen",
                            "Turing cannot show this value this way",
                        );
                        continue;
                    }
                }
            }
            Layer::Clock { format, .. } => match format {
                ClockFormat::Time | ClockFormat::TimeSeconds => "DATE.HOUR.TEXT".to_string(),
                _ => "DATE.DAY.TEXT".to_string(),
            },
            _ => continue,
        };
        let full = format!("{stats_root}.{path}");
        if used.contains(&full) || root.exists(&full) {
            report.lost(
                label,
                "Turing kann jeden Wert nur einmal zeigen",
                "Turing can show each value only once",
            );
            continue;
        }
        used.insert(full.clone());
        // INTERVAL an die Gruppe (CPU.PERCENTAGE, GPU, MEMORY, …)
        let parts: Vec<&str> = path.split('.').collect();
        let group = if parts[0] == "CPU" {
            format!("{stats_root}.CPU.{}", parts[1])
        } else {
            format!("{stats_root}.{}", parts[0])
        };
        root.child(&group).set("INTERVAL", "1");

        let node = root.child(&full);
        node.set("SHOW", "True");
        match l {
            Layer::Sensor { rect, style, .. } | Layer::Clock { rect, style, .. } => {
                text_node(
                    node,
                    rect,
                    style,
                    px,
                    sy,
                    &dir_name,
                    pkg,
                    &mut fonts_copied,
                    &mut why,
                );
                if let Layer::Sensor {
                    format,
                    prefix,
                    suffix,
                    sensor,
                    ..
                } = l
                {
                    node.set("SHOW_UNIT", b(*format == ValueFormat::ValueUnit));
                    if !prefix.is_empty() || !suffix.is_empty() {
                        why.push(("ohne Vor-/Nachtext", "without prefix/suffix"));
                    }
                    if !matches!(
                        de_sensors::unit_of(sensor),
                        Some(de_sensors::Unit::Percent | de_sensors::Unit::Celsius)
                    ) {
                        why.push(("Turing zeigt eigene Einheit", "Turing uses its own unit"));
                    }
                }
                if let Layer::Clock { format, .. } = l {
                    let f = match format {
                        ClockFormat::Time => "short",
                        ClockFormat::TimeSeconds => "medium",
                        ClockFormat::DateShort => "short",
                        ClockFormat::DateIso => "yyyy-MM-dd",
                        ClockFormat::DateLong => "long",
                        ClockFormat::Weekday => "EEEE",
                        ClockFormat::WeekdayShort | ClockFormat::WeekdayShortEn => "EEE",
                        ClockFormat::Year => "yyyy",
                        ClockFormat::Month => "MM",
                        ClockFormat::Day => "dd",
                        ClockFormat::Hour => "HH",
                        ClockFormat::Minute => "mm",
                        ClockFormat::Hour12 => "hh",
                        ClockFormat::Second => "ss",
                    };
                    node.set("FORMAT", q(f));
                    why.push((
                        "Format nach Turing-Sprache",
                        "format follows Turing's locale",
                    ));
                }
            }
            Layer::Bar {
                rect,
                min,
                max,
                color,
                radius,
                vertical,
                ..
            } => {
                let (x, y, w, h) = px(rect);
                node.set("X", n(x));
                node.set("Y", n(y));
                node.set("WIDTH", n(w));
                node.set("HEIGHT", n(h));
                node.set("MIN_VALUE", format!("{min}"));
                node.set("MAX_VALUE", format!("{max}"));
                node.set("BAR_COLOR", rgb(color));
                node.set("BAR_OUTLINE", "False");
                node.set("BACKGROUND_IMAGE", "background.png");
                if *radius > 0.0 {
                    why.push(("eckig statt abgerundet", "square instead of rounded"));
                }
                if *vertical != (h > w) {
                    why.push(("Richtung folgt der Form", "direction follows the shape"));
                }
                if alpha_lost(color) {
                    why.push(("ohne Transparenz", "without transparency"));
                }
            }
            Layer::Ring {
                rect,
                min,
                max,
                color,
                background,
                thickness,
                start,
                sweep,
                ..
            } => {
                let (x, y, w, h) = px(rect);
                let r = w.min(h) / 2.0;
                let a0 = (start - 90.0).rem_euclid(360.0);
                let a1 = (a0 + sweep).rem_euclid(360.0);
                node.set("X", n(x + w / 2.0));
                node.set("Y", n(y + h / 2.0));
                node.set("RADIUS", n(r));
                node.set("WIDTH", n((thickness * sy).clamp(1.0, r)));
                node.set("MIN_VALUE", format!("{min}"));
                node.set("MAX_VALUE", format!("{max}"));
                node.set("ANGLE_START", n(a0));
                node.set(
                    "ANGLE_END",
                    n(if (a1 - a0).abs() < 0.5 && *sweep > 359.0 {
                        a0 + 360.0
                    } else {
                        a1
                    }),
                );
                node.set("ANGLE_STEPS", "1");
                node.set("ANGLE_SEP", "0");
                node.set("CLOCKWISE", "True");
                node.set("BAR_COLOR", rgb(color));
                // Der Ringhintergrund steckt schon in background.png.
                let _ = background;
                node.set("DRAW_BAR_BACKGROUND", "False");
                node.set("SHOW_TEXT", "False");
                node.set("BACKGROUND_IMAGE", "background.png");
                if alpha_lost(color) {
                    why.push(("ohne Transparenz", "without transparency"));
                }
            }
            Layer::Graph {
                rect,
                min,
                max,
                color,
                points,
                ..
            } => {
                let (x, y, w, h) = px(rect);
                node.set("X", n(x));
                node.set("Y", n(y));
                node.set("WIDTH", n(w));
                node.set("HEIGHT", n(h));
                node.set("MIN_VALUE", format!("{min}"));
                node.set("MAX_VALUE", format!("{max}"));
                node.set("HISTORY_SIZE", points.to_string());
                node.set("AUTOSCALE", "False");
                node.set("LINE_COLOR", rgb(color));
                node.set("LINE_WIDTH", "2");
                node.set("AXIS", "False");
                node.set("BACKGROUND_IMAGE", "background.png");
                why.push(("nur Linie, ohne Fläche", "line only, no area fill"));
            }
            _ => {}
        }
        if why.is_empty() {
            report.taken(label);
        } else {
            let de: Vec<&str> = why.iter().map(|w| w.0).collect();
            let en: Vec<&str> = why.iter().map(|w| w.1).collect();
            report.approx(label, &de.join("; "), &en.join("; "));
        }
    }
    for (asset, file) in &fonts_copied {
        if let Some(bytes) = pkg.assets.get(asset) {
            std::fs::write(dir.join(file), bytes).map_err(io)?;
        }
    }

    if !root.exists("STATS") {
        root.set("STATS", "{}");
    }
    let mut out = String::from("---\n# Erstellt mit Display Engine\n");
    root.write(&mut out, 0);
    std::fs::write(dir.join("theme.yaml"), out).map_err(io)?;
    // Vorschau: Hintergrund mit Beispielwerten
    let mut full = pkg.clone();
    full.theme.canvas.width = tw;
    full.theme.canvas.height = th;
    let mut r = de_theme::Renderer::new(full, true);
    let _ = r
        .render(&crate::sample_values(), &de_theme::clock::now())
        .save(dir.join("preview.png"));
    Ok(report)
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[allow(clippy::too_many_arguments)]
fn text_node(
    node: &mut Node,
    rect: &Rect,
    style: &de_theme::model::TextStyle,
    px: impl Fn(&Rect) -> (f32, f32, f32, f32),
    sy: f32,
    dir_name: &str,
    pkg: &Package,
    fonts: &mut Vec<(String, String)>,
    why: &mut Vec<(&'static str, &'static str)>,
) {
    let (x, y, w, h) = px(rect);
    let (ax, anchor) = match style.align {
        Align::Left => (x, "lm"),
        Align::Center => (x + w / 2.0, "mm"),
        Align::Right => (x + w, "rm"),
    };
    node.set("X", n(ax));
    node.set("Y", n(y + h / 2.0));
    node.set("ANCHOR", q(anchor));
    let font = if style.font.starts_with("assets/") && pkg.assets.contains_key(&style.font) {
        let file = style.font.trim_start_matches("assets/").to_string();
        if !fonts.iter().any(|(a, _)| a == &style.font) {
            fonts.push((style.font.clone(), file.clone()));
        }
        format!("../themes/{dir_name}/{file}")
    } else {
        why.push(("Schrift ersetzt durch Roboto", "font replaced by Roboto"));
        if style.bold {
            "roboto/Roboto-Bold.ttf".to_string()
        } else {
            "roboto/Roboto-Regular.ttf".to_string()
        }
    };
    node.set("FONT", q(&font));
    node.set("FONT_SIZE", n((style.size * sy).max(1.0)));
    node.set("FONT_COLOR", rgb(&style.color));
    node.set("BACKGROUND_IMAGE", "background.png");
    if alpha_lost(&style.color) {
        why.push(("ohne Transparenz", "without transparency"));
    }
}
