// SPDX-License-Identifier: GPL-3.0-or-later
//! `.detheme`-Datei (ZIP) oder Ordner laden, prüfen und speichern.
//!
//! Ein Theme ist reine Daten: kein Skript, keine Pfade nach außen. Dateien werden nie auf die
//! Platte entpackt, sondern nur über ihren Namen im Speicher gelesen. Grenzen schützen vor
//! übergroßen oder absichtlich kaputten Dateien.

use crate::model::{FORMAT, ForkOf, Layer, Theme, VERSION, parse_color};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use thiserror::Error;

pub const MAX_FILES: usize = 256;
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 96 * 1024 * 1024;
pub const MAX_LAYERS: usize = 256;
pub const MAX_CANVAS: u32 = 4096;

#[derive(Debug, Error, PartialEq)]
pub enum ThemeError {
    #[error("Datei nicht gefunden")]
    Missing,
    #[error("Datei lässt sich nicht lesen: {0}")]
    Io(String),
    #[error("Kein gültiges Theme-Archiv: {0}")]
    Zip(String),
    #[error("theme.json fehlt")]
    NoJson,
    #[error("theme.json ist fehlerhaft: {0}")]
    Json(String),
    #[error("Unbekanntes Format „{0}“ (erwartet: detheme)")]
    Format(String),
    #[error("Theme-Version {0} ist neuer als dieses Programm (kann bis {VERSION})")]
    Version(u32),
    #[error("Theme zu groß: {0}")]
    TooLarge(String),
    #[error("Ebene {layer}: {msg}")]
    Layer { layer: usize, msg: String },
    #[error("Leinwand: {0}")]
    Canvas(String),
    #[error("Eigenschaft „{id}“: {msg}")]
    Property { id: String, msg: String },
}

/// Ein geladenes Theme mit seinen Dateien (`assets/…`).
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub theme: Theme,
    pub assets: BTreeMap<String, Vec<u8>>,
}

/// Erlaubte Namen im Archiv: `theme.json`, `preview.png`, `preview.gif` (kurze Vorschau-Animation
/// fürs Teilen), `assets/<name>` ohne Unterordner-Tricks.
pub fn safe_name(name: &str) -> bool {
    if name == "theme.json" || name == "preview.png" || name == "preview.gif" {
        return true;
    }
    let Some(rest) = name.strip_prefix("assets/") else {
        return false;
    };
    !rest.is_empty()
        && rest.len() <= 128
        && rest
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        && !rest.starts_with('.')
        && !rest.contains("..")
}

/// Längste Seite des eingebetteten Vorschaubilds. Themes sind höchstens so groß wie die
/// größten Displays; darüber wird verkleinert.
pub const PREVIEW_MAX: u32 = 1920;

/// Vorschaubild für `preview.png`: in voller Theme-Größe (lange Seite höchstens
/// [`PREVIEW_MAX`]), damit Bibliothek und „Entdecken“ es scharf zeigen können, ohne das Theme
/// zu laden.
pub fn preview_png(img: &image::RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let long = w.max(h).max(1);
    let small;
    let img = if long > PREVIEW_MAX {
        let s = PREVIEW_MAX as f32 / long as f32;
        small = image::imageops::resize(
            img,
            ((w as f32 * s).round() as u32).max(1),
            ((h as f32 * s).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
        &small
    } else {
        img
    };
    let mut out = Vec::new();
    let _ = img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

/// Nur `preview.png` aus einer `.detheme`-Datei (ohne Bilder und Videos zu laden).
pub fn read_preview(path: &Path) -> Option<Vec<u8>> {
    let f = std::fs::File::open(path).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut e = z.by_name("preview.png").ok()?;
    let mut buf = Vec::new();
    (&mut e)
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut buf)
        .ok()?;
    (buf.len() as u64 <= MAX_FILE_BYTES).then_some(buf)
}

/// Nur `preview.gif` (kurze Vorschau-Animation) aus einer `.detheme`-Datei.
fn read_anim(path: &Path) -> Option<Vec<u8>> {
    let f = std::fs::File::open(path).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut e = z.by_name("preview.gif").ok()?;
    let mut buf = Vec::new();
    (&mut e)
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut buf)
        .ok()?;
    (buf.len() as u64 <= MAX_FILE_BYTES).then_some(buf)
}

/// Eigene Version („Fork“) von `src` als neue Datei `dst` anlegen. Name bekommt `name`,
/// Urheber wird geleert (das ist jetzt, wer den Fork teilt), `fork_of` nennt das Vorbild.
/// Hat `src` selbst schon ein Vorbild und `parent` ist `None`, bleibt dieses stehen. Vorschau
/// und Animation werden mitkopiert. `dst` darf nicht schon existieren.
pub fn fork(src: &Path, dst: &Path, name: &str, parent: Option<ForkOf>) -> Result<(), ThemeError> {
    if dst.exists() {
        return Err(ThemeError::Io(format!("{} existiert schon", dst.display())));
    }
    let mut pkg = Package::load(src)?;
    let meta = &mut pkg.theme.meta;
    if parent.is_some() {
        meta.fork_of = parent;
    }
    meta.name = name.to_string();
    meta.author.clear();
    pkg.save_with_previews(dst, read_preview(src).as_deref(), read_anim(src).as_deref())
}

impl Package {
    /// Lädt eine `.detheme`-Datei oder einen Ordner mit `theme.json`.
    pub fn load(path: &Path) -> Result<Self, ThemeError> {
        if !path.exists() {
            return Err(ThemeError::Missing);
        }
        let files = if path.is_dir() {
            read_dir(path)?
        } else {
            let f = std::fs::File::open(path).map_err(|e| ThemeError::Io(e.to_string()))?;
            read_zip(f)?
        };
        Self::from_files(files)
    }

    /// Liest nur `theme.json` (ohne Bilder und Videos), etwa für Eigenschaften und Zielgröße.
    /// Nicht geprüft.
    pub fn load_theme_only(path: &Path) -> Result<Theme, ThemeError> {
        let json = if path.is_dir() {
            std::fs::read(path.join("theme.json")).map_err(|_| ThemeError::NoJson)?
        } else {
            let f = std::fs::File::open(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => ThemeError::Missing,
                _ => ThemeError::Io(e.to_string()),
            })?;
            let mut z = zip::ZipArchive::new(f).map_err(|e| ThemeError::Zip(e.to_string()))?;
            let mut e = z.by_name("theme.json").map_err(|_| ThemeError::NoJson)?;
            let mut buf = Vec::new();
            (&mut e)
                .take(MAX_FILE_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| ThemeError::Zip(e.to_string()))?;
            buf
        };
        serde_json::from_slice(&json).map_err(|e| ThemeError::Json(e.to_string()))
    }

    pub fn from_files(mut files: BTreeMap<String, Vec<u8>>) -> Result<Self, ThemeError> {
        let json = files.remove("theme.json").ok_or(ThemeError::NoJson)?;
        let theme: Theme =
            serde_json::from_slice(&json).map_err(|e| ThemeError::Json(e.to_string()))?;
        files.remove("preview.png");
        files.remove("preview.gif");
        let p = Package {
            theme,
            assets: files,
        };
        p.validate()?;
        Ok(p)
    }

    /// Prüft Format, Grenzen, Farben, Sensornamen und dass jedes Bild im Theme liegt.
    pub fn validate(&self) -> Result<(), ThemeError> {
        let t = &self.theme;
        if t.format != FORMAT {
            return Err(ThemeError::Format(t.format.clone()));
        }
        if t.version > VERSION {
            return Err(ThemeError::Version(t.version));
        }
        let c = &t.canvas;
        if !(16..=MAX_CANVAS).contains(&c.width) || !(16..=MAX_CANVAS).contains(&c.height) {
            return Err(ThemeError::Canvas(format!(
                "Größe {}×{} außerhalb 16–{MAX_CANVAS}",
                c.width, c.height
            )));
        }
        if parse_color(&c.background).is_none() {
            return Err(ThemeError::Canvas(format!("Farbe „{}“", c.background)));
        }
        if !(0.5..=crate::anim::MAX_DURATION).contains(&c.duration) {
            return Err(ThemeError::Canvas(
                "Länge der Animation außerhalb 0,5–120 Sekunden".into(),
            ));
        }
        if t.layers.len() > MAX_LAYERS {
            return Err(ThemeError::TooLarge(format!(
                "mehr als {MAX_LAYERS} Ebenen"
            )));
        }
        check_props(t)?;
        if let Some(a) = &t.audio {
            if !is_audio_name(&a.src) {
                return Err(ThemeError::Canvas(format!(
                    "„{}“ ist keine Tondatei (MP3, WAV, M4A, AAC, WMA, FLAC, OGG)",
                    a.src
                )));
            }
            if !self.assets.contains_key(&a.src) {
                return Err(ThemeError::Canvas(format!(
                    "Ton „{}“ fehlt im Theme",
                    a.src
                )));
            }
            if !(0.0..=1.0).contains(&a.volume) {
                return Err(ThemeError::Canvas("Lautstärke außerhalb 0–100 %".into()));
            }
        }
        for (i, l) in t.layers.iter().enumerate() {
            check_layer(l, &self.assets).map_err(|msg| ThemeError::Layer { layer: i + 1, msg })?;
            check_fx(l, t).map_err(|msg| ThemeError::Layer { layer: i + 1, msg })?;
        }
        Ok(())
    }

    /// Speichert als `.detheme` (ZIP).
    pub fn save(&self, path: &Path) -> Result<(), ThemeError> {
        self.save_with_preview(path, None)
    }

    /// Speichert als `.detheme` mit Vorschaubild (`preview.png`, PNG-Daten).
    pub fn save_with_preview(&self, path: &Path, preview: Option<&[u8]>) -> Result<(), ThemeError> {
        self.save_with_previews(path, preview, None)
    }

    /// Wie `save_with_preview`, dazu optional eine kurze Animation (`preview.gif`, GIF-Daten).
    pub fn save_with_previews(
        &self,
        path: &Path,
        preview: Option<&[u8]>,
        anim: Option<&[u8]>,
    ) -> Result<(), ThemeError> {
        self.validate()?;
        let io = |e: std::io::Error| ThemeError::Io(e.to_string());
        let zerr = |e: zip::result::ZipError| ThemeError::Zip(e.to_string());
        let tmp = path.with_extension("detheme.tmp");
        {
            let f = std::fs::File::create(&tmp).map_err(io)?;
            let mut z = zip::ZipWriter::new(f);
            let opt = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            z.start_file("theme.json", opt).map_err(zerr)?;
            let json = serde_json::to_vec_pretty(&self.theme)
                .map_err(|e| ThemeError::Json(e.to_string()))?;
            z.write_all(&json).map_err(io)?;
            if let Some(png) = preview {
                z.start_file("preview.png", opt).map_err(zerr)?;
                z.write_all(png).map_err(io)?;
            }
            if let Some(gif) = anim {
                // GIF ist schon gepackt.
                let stored = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored);
                z.start_file("preview.gif", stored).map_err(zerr)?;
                z.write_all(gif).map_err(io)?;
            }
            for (name, data) in &self.assets {
                z.start_file(name.as_str(), opt).map_err(zerr)?;
                z.write_all(data).map_err(io)?;
            }
            z.finish().map_err(zerr)?;
        }
        std::fs::rename(&tmp, path).map_err(io)
    }
}

fn check_layer(l: &Layer, assets: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let color = |c: &str| {
        parse_color(c)
            .map(|_| ())
            .ok_or_else(|| format!("Farbe „{c}“ ist kein #rrggbb oder #rrggbbaa"))
    };
    if let Some(s) = l.sensor()
        && de_sensors::unit_of(s).is_none()
    {
        return Err(format!("unbekannter Sensor „{s}“"));
    }
    match l {
        Layer::Rect { color: c, .. } => color(c),
        Layer::Cover { .. } => Ok(()),
        Layer::Model {
            src,
            color: c,
            rx,
            ry,
            rz,
            spin,
            ..
        } => {
            if ![*rx, *ry, *rz]
                .iter()
                .all(|a| (-3600.0..=3600.0).contains(a))
                || !(0.0..=600.0).contains(spin)
            {
                return Err("3D-Objekt: Drehung außerhalb des Bereichs".into());
            }
            match src.strip_prefix(crate::mesh::BUILTIN) {
                Some(shape) if crate::mesh::SHAPES.contains(&shape) => {}
                Some(shape) => return Err(format!("unbekannte 3D-Form „{shape}“")),
                None => {
                    let bytes = assets
                        .get(src)
                        .ok_or_else(|| format!("3D-Objekt „{src}“ fehlt im Theme"))?;
                    crate::mesh::load(src, bytes)?;
                }
            }
            color(c)
        }
        Layer::Particles {
            effect,
            color: c,
            amount,
            speed,
            size,
            ..
        } => {
            if !crate::model::EFFECTS.contains(&effect.as_str()) {
                return Err("Effekt: rain, snow oder leaves".into());
            }
            if !(1..=300).contains(amount)
                || !(10..=400).contains(speed)
                || !(25..=400).contains(size)
            {
                return Err("Effekt: Wert außerhalb des Bereichs".into());
            }
            color(c)
        }
        Layer::Visualizer { color: c, bars, .. } => {
            if !(1..=64).contains(bars) {
                return Err("Visualizer: 1 bis 64 Balken".into());
            }
            color(c)
        }
        Layer::Image { src, .. } => {
            if assets.contains_key(src) {
                Ok(())
            } else {
                Err(format!("Bild „{src}“ fehlt im Theme"))
            }
        }
        Layer::Video {
            src,
            poster,
            crop,
            rotate,
            ..
        } => {
            if ![0, 90, 180, 270].contains(rotate) {
                return Err(format!(
                    "Drehung {rotate}° beim Video: erlaubt sind 0, 90, 180, 270"
                ));
            }
            if !is_video_name(src) {
                return Err(format!(
                    "„{src}“ ist kein Video (MP4, M4V, MOV, WMV, AVI, MKV)"
                ));
            }
            if !assets.contains_key(src) {
                return Err(format!("Video „{src}“ fehlt im Theme"));
            }
            if let Some(p) = poster
                && !assets.contains_key(p)
            {
                return Err(format!("Standbild „{p}“ fehlt im Theme"));
            }
            if let Some(c) = crop {
                let ok = [c.x, c.y, c.w, c.h].iter().all(|v| v.is_finite())
                    && c.x >= 0.0
                    && c.y >= 0.0
                    && c.w > 0.0
                    && c.h > 0.0
                    && c.x + c.w <= 1.001
                    && c.y + c.h <= 1.001;
                if !ok {
                    return Err("Videoausschnitt liegt außerhalb des Videos".into());
                }
            }
            Ok(())
        }
        Layer::Text { style, .. } | Layer::Sensor { style, .. } | Layer::Clock { style, .. } => {
            color(&style.color)?;
            if !style.gradient.is_empty() {
                color(&style.gradient)?;
            }
            if style.gradient_dir > 3 {
                return Err("Richtung des Farbverlaufs ungültig".into());
            }
            if style.font.starts_with("assets/") && !assets.contains_key(&style.font) {
                return Err(format!("Schrift „{}“ fehlt im Theme", style.font));
            }
            if !(0.005..=1.0).contains(&style.size) {
                return Err(format!("Schriftgröße {} außerhalb 0,005–1", style.size));
            }
            Ok(())
        }
        Layer::Bar {
            color: c,
            background,
            min,
            max,
            ..
        }
        | Layer::Ring {
            color: c,
            background,
            min,
            max,
            ..
        } => {
            color(c)?;
            color(background)?;
            if max <= min {
                return Err("max muss größer als min sein".into());
            }
            Ok(())
        }
        Layer::Graph {
            color: c,
            min,
            max,
            points,
            ..
        } => {
            color(c)?;
            if max <= min {
                return Err("max muss größer als min sein".into());
            }
            if !(2..=3600).contains(points) {
                return Err("points muss zwischen 2 und 3600 liegen".into());
            }
            Ok(())
        }
    }
}

fn read_zip(f: std::fs::File) -> Result<BTreeMap<String, Vec<u8>>, ThemeError> {
    let zerr = |e: zip::result::ZipError| ThemeError::Zip(e.to_string());
    let mut z = zip::ZipArchive::new(f).map_err(zerr)?;
    if z.len() > MAX_FILES {
        return Err(ThemeError::TooLarge(format!(
            "mehr als {MAX_FILES} Dateien"
        )));
    }
    let mut out = BTreeMap::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(zerr)?;
        if e.is_dir() {
            continue;
        }
        let name = e.name().to_string();
        if !safe_name(&name) {
            // Fremde Dateien (z. B. von einem Packprogramm) werden ignoriert, nie entpackt.
            continue;
        }
        // Nicht der Angabe im Archiv trauen: höchstens die Grenze + 1 lesen.
        let mut buf = Vec::new();
        (&mut e)
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| ThemeError::Zip(e.to_string()))?;
        if buf.len() as u64 > MAX_FILE_BYTES {
            return Err(ThemeError::TooLarge(format!("{name} über 32 MB")));
        }
        total += buf.len() as u64;
        if total > MAX_TOTAL_BYTES {
            return Err(ThemeError::TooLarge("zusammen über 96 MB".into()));
        }
        out.insert(name, buf);
    }
    Ok(out)
}

fn read_dir(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, ThemeError> {
    let io = |e: std::io::Error| ThemeError::Io(e.to_string());
    let mut out = BTreeMap::new();
    let mut total = 0u64;
    let mut add = |name: String, p: &Path| -> Result<(), ThemeError> {
        if !safe_name(&name) {
            return Ok(());
        }
        let len = std::fs::metadata(p).map_err(io)?.len();
        if len > MAX_FILE_BYTES {
            return Err(ThemeError::TooLarge(format!("{name} über 32 MB")));
        }
        total += len;
        if total > MAX_TOTAL_BYTES {
            return Err(ThemeError::TooLarge("zusammen über 96 MB".into()));
        }
        out.insert(name, std::fs::read(p).map_err(io)?);
        Ok(())
    };
    if !dir.join("theme.json").is_file() {
        return Err(ThemeError::NoJson);
    }
    add("theme.json".into(), &dir.join("theme.json"))?;
    let assets = dir.join("assets");
    if assets.is_dir() {
        let mut n = 0;
        for e in std::fs::read_dir(&assets).map_err(io)? {
            let e = e.map_err(io)?;
            if !e.file_type().map_err(io)?.is_file() {
                continue;
            }
            n += 1;
            if n > MAX_FILES {
                return Err(ThemeError::TooLarge(format!(
                    "mehr als {MAX_FILES} Dateien"
                )));
            }
            let name = format!("assets/{}", e.file_name().to_string_lossy());
            add(name, &e.path())?;
        }
    }
    Ok(out)
}

/// Eigene Eigenschaften: Anzahl, eindeutige Kennungen, gültige Standardwerte.
fn check_props(t: &crate::model::Theme) -> Result<(), ThemeError> {
    use crate::model::PropKind;
    if t.properties.len() > crate::edit::MAX_PROPS {
        return Err(ThemeError::TooLarge(format!(
            "mehr als {} Eigenschaften",
            crate::edit::MAX_PROPS
        )));
    }
    for (i, p) in t.properties.iter().enumerate() {
        let err = |msg: &str| ThemeError::Property {
            id: p.id.clone(),
            msg: msg.into(),
        };
        let id_ok = !p.id.is_empty()
            && p.id.len() <= 32
            && p.id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !id_ok {
            return Err(err(
                "Kennung nur aus a–z, 0–9, _ und -, höchstens 32 Zeichen",
            ));
        }
        if t.properties[..i].iter().any(|q| q.id == p.id) {
            return Err(err("Kennung doppelt"));
        }
        if p.label.chars().count() > 48 {
            return Err(err("Name länger als 48 Zeichen"));
        }
        if let PropKind::Slider { min, max, .. } = p.kind
            && !(min.is_finite() && max.is_finite() && min < max)
        {
            return Err(err("Bereich ungültig"));
        }
        if !crate::edit::valid_prop_value(p, &p.default_text()) {
            return Err(err("Standardwert ungültig"));
        }
    }
    Ok(())
}

/// Ebenen-Einstellungen: Wertebereiche und Verknüpfungen auf passende Eigenschaften.
fn check_fx(l: &crate::model::LayerEntry, t: &crate::model::Theme) -> Result<(), String> {
    let fx = &l.fx;
    if fx.keys.len() > crate::anim::MAX_KEYS
        || !fx.keys.windows(2).all(|w| w[0].t < w[1].t)
        || !fx.keys.iter().all(|k| {
            (0.0..=crate::anim::MAX_DURATION).contains(&k.t)
                && [k.x, k.y, k.rotate, k.rx, k.ry]
                    .iter()
                    .all(|v| (-3600.0..=3600.0).contains(v))
                && (0.0..=100.0).contains(&k.sx)
                && (0.0..=100.0).contains(&k.sy)
                && (0.0..=1.0).contains(&k.opacity)
        })
    {
        return Err("Schlüsselbilder ungültig".into());
    }
    if !(0.0..=1.0).contains(&fx.opacity) || !(0.0..=1.0).contains(&fx.amount) {
        return Err("Deckkraft oder Stärke außerhalb 0–1".into());
    }
    if !(0.1..=600.0).contains(&fx.period) || !(-360.0..=360.0).contains(&fx.rotate) {
        return Err("Dauer oder Drehung außerhalb des Bereichs".into());
    }
    if !fx.rotate_from.is_empty() {
        if de_sensors::unit_of(&fx.rotate_from).is_none()
            && !crate::model::CLOCK_NEEDLES.contains(&fx.rotate_from.as_str())
        {
            return Err(format!(
                "unbekannter Sensor „{}“ für den Zeiger",
                fx.rotate_from
            ));
        }
        if !(fx.rotate_min.is_finite() && fx.rotate_max.is_finite())
            || fx.rotate_max <= fx.rotate_min
            || !(-720.0..=720.0).contains(&fx.rotate_sweep)
        {
            return Err("Zeiger: Bereich oder Umfang ungültig".into());
        }
    }
    for (id, kind) in [
        (&fx.show_if, "toggle"),
        (&fx.color_from, "color"),
        (&fx.text_from, "text"),
        (&fx.opacity_from, "slider"),
    ] {
        if id.is_empty()
            || kind == "color" && *id == crate::model::COVER_COLOR
            || kind == "toggle" && crate::model::SHOW_IF_BUILTIN.contains(&id.as_str())
        {
            continue;
        }
        let ok = t
            .properties
            .iter()
            .any(|p| p.id == *id && crate::edit::prop_kind_key(&p.kind) == kind);
        if !ok {
            return Err(format!("Verknüpfung auf unbekannte Eigenschaft „{id}“"));
        }
    }
    Ok(())
}

/// Videoformate, die als Video-Ebene erlaubt sind.
pub const VIDEO_EXTENSIONS: [&str; 6] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv"];

/// Endet der Name auf ein erlaubtes Videoformat?
/// Dateiendungen für Ton in Themes.
pub const AUDIO_EXTENSIONS: [&str; 7] = ["mp3", "wav", "m4a", "aac", "wma", "flac", "ogg"];

pub fn is_audio_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn is_video_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}
