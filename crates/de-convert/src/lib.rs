// SPDX-License-Identifier: GPL-3.0-or-later
//! Converter for foreign theme formats.
//!
//! Every import yields a `.detheme` package and a [`Report`] that says for each element, whether it
//! was adopted, approximated or lost – with the reason. Foreign files are pure data: nothing is
//! executed and no object is created from type names in the file.
//!
//! | Format | Import | Export |
//! |---|---|---|
//! | TURZX `.turtheme` | yes | yes (App 4.2.1.3) |
//! | TURZX `.data` (old 3.5″ themes) | yes | no |
//! | turing-smart-screen-python `theme.yaml` | yes | yes |
//! | libre-panel `theme.json` | yes | yes |
//! | Bezel `.bezeltheme` / `theme.json` | yes | yes |

mod colors;
mod common;
pub mod jsonexport;
pub mod jsonthemes;
pub mod nrbf;
pub mod report;
pub mod turing;
pub mod turzx;
mod turzx_classes;
pub mod turzx_export;
pub mod vendor;

pub use report::{Entry, Report, Status};

use de_theme::Package;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Turtheme,
    TurzxData,
    TuringYaml,
    LibrePanel,
    Bezel,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Turtheme => "TURZX (.turtheme)",
            Format::TurzxData => "TURZX 3,5″ (.data)",
            Format::TuringYaml => "turing-smart-screen (theme.yaml)",
            Format::LibrePanel => "libre-panel (theme.json)",
            Format::Bezel => "Bezel (.bezeltheme)",
        }
    }
}

#[derive(Debug)]
pub struct Imported {
    pub package: Package,
    pub report: Report,
    pub format: Format,
}

#[derive(Debug, Error, PartialEq)]
pub enum ConvertError {
    #[error("Datei lässt sich nicht lesen: {0}")]
    Io(String),
    #[error(
        "Dieses Format wird nicht unterstützt. Unterstützt sind: {}",
        SUPPORTED
    )]
    Unknown,
    #[error("Datei ist zu groß")]
    TooLarge,
    #[error("Datei ist beschädigt ({0:?})")]
    Nrbf(nrbf::NrbfError),
    #[error("Kein Theme in der Datei")]
    NotTheme,
    #[error("Unerwarteter Inhalt „{0}“ – aus Sicherheitsgründen abgelehnt")]
    UnknownClass(String),
    #[error("Leinwandgröße {0}×{1} wird nicht unterstützt")]
    Canvas(i64, i64),
    #[error("Kein Hintergrundbild in der Datei")]
    NoBackground,
    #[error("YAML-Fehler: {0}")]
    Yaml(String),
    #[error("JSON-Fehler: {0}")]
    Json(String),
    #[error("Unbekannte Bildschirmgröße {0}")]
    Size(String),
    #[error("Ergebnis ist kein gültiges Theme: {0}")]
    Theme(String),
}

impl ConvertError {
    /// Message in the requested language.
    pub fn message(&self, german: bool) -> String {
        if german {
            return self.to_string();
        }
        match self {
            ConvertError::Io(e) => format!("cannot read the file: {e}"),
            ConvertError::Unknown => {
                format!("this format is not supported. Supported: {SUPPORTED}")
            }
            ConvertError::TooLarge => "file is too large".into(),
            ConvertError::Nrbf(e) => format!("file is damaged ({e:?})"),
            ConvertError::NotTheme => "no theme in the file".into(),
            ConvertError::UnknownClass(c) => {
                format!("unexpected content \"{c}\" – rejected for safety")
            }
            ConvertError::Canvas(w, h) => format!("canvas size {w}×{h} is not supported"),
            ConvertError::NoBackground => "no background image in the file".into(),
            ConvertError::Yaml(e) => format!("YAML error: {e}"),
            ConvertError::Json(e) => format!("JSON error: {e}"),
            ConvertError::Size(s) => format!("unknown display size {s}"),
            ConvertError::Theme(e) => format!("result is not a valid theme: {e}"),
        }
    }
}

impl From<nrbf::NrbfError> for ConvertError {
    fn from(e: nrbf::NrbfError) -> Self {
        ConvertError::Nrbf(e)
    }
}

/// All readable formats (for messages).
pub const SUPPORTED: &str = "TURZX (.turtheme, .data), turing-smart-screen (theme.yaml), \
libre-panel (theme.json), Bezel (.bezeltheme)";

/// Detect format by extension or folder contents; for foreign or missing extension, by content.
pub fn detect(path: &Path) -> Option<Format> {
    detect_by_name(path).or_else(|| sniff_content(path))
}

/// Inspect content: NRBF (TURZX), Zip with `theme.json` (Bezel), JSON or Turing-YAML.
fn sniff_content(path: &Path) -> Option<Format> {
    use std::io::Read;
    let m = std::fs::metadata(path).ok()?;
    if !m.is_file() || m.len() > nrbf::MAX_INPUT as u64 {
        return None;
    }
    let mut head = [0u8; 512];
    let n = std::fs::File::open(path).ok()?.read(&mut head).ok()?;
    let head = &head[..n];
    // NRBF starts with SerializedStreamHeader (Satz 0, root, header, version 1.0).
    if head.len() >= 17 && head[0] == 0 && head[9..17] == [1, 0, 0, 0, 0, 0, 0, 0] {
        let bytes = std::fs::read(path).ok()?;
        let g = nrbf::parse(&bytes).ok()?;
        let class = g.root().map(|o| o.class.clone())?;
        return Some(if class.ends_with(".Theme") {
            Format::Turtheme
        } else {
            Format::TurzxData
        });
    }
    if head.starts_with(b"PK\x03\x04") {
        let f = std::fs::File::open(path).ok()?;
        let z = zip::ZipArchive::new(f).ok()?;
        return z
            .file_names()
            .any(|n| n == "theme.json")
            .then_some(Format::Bezel);
    }
    let text = std::str::from_utf8(head)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim_start();
    if text.starts_with('{') {
        return sniff_json(path);
    }
    // Turing: YAML with `display:` and `static_images:`/`STATS:`
    if m.len() <= 1 << 20 {
        let s = std::fs::read_to_string(path).ok()?;
        if s.lines().any(|l| l.starts_with("display:"))
            && s.lines()
                .any(|l| l.starts_with("STATS:") || l.starts_with("static_images:"))
        {
            return Some(Format::TuringYaml);
        }
    }
    None
}

fn detect_by_name(path: &Path) -> Option<Format> {
    if path.is_dir() {
        if path.join("theme.yaml").is_file() {
            return Some(Format::TuringYaml);
        }
        return sniff_json(&path.join("theme.json"));
    }
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "turtheme" => Some(Format::Turtheme),
        "data" => Some(Format::TurzxData),
        "yaml" | "yml" => Some(Format::TuringYaml),
        "bezeltheme" => Some(Format::Bezel),
        "json" => sniff_json(path),
        _ => None,
    }
}

/// Briefly inspect JSON file: libre-panel, Bezel or neither.
fn sniff_json(p: &Path) -> Option<Format> {
    let m = std::fs::metadata(p).ok()?;
    if !m.is_file() || m.len() > 4 * 1024 * 1024 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
    jsonthemes::sniff(&v)
}

/// Read and convert a foreign theme. The result is checked. What the user supplies themselves when
/// the converter did not find it.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// Background video (only `.turtheme`).
    pub video: Option<std::path::PathBuf>,
    /// Font files (TTF, OTF, TTC) that are not installed; matched by their name.
    pub fonts: Vec<std::path::PathBuf>,
    /// File chosen for a font family (family → file), even if it has a different name.
    pub font_for: std::collections::BTreeMap<String, std::path::PathBuf>,
}

thread_local! {
    static FONT_SOURCES: std::cell::RefCell<Vec<std::path::PathBuf>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static FONT_FOR: std::cell::RefCell<std::collections::BTreeMap<String, std::path::PathBuf>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// Selected file for a font family (see [`Extras::font_for`]).
pub(crate) fn chosen_font(family: &str) -> Option<std::path::PathBuf> {
    FONT_FOR.with(|m| {
        m.borrow()
            .iter()
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(family.trim()))
            .map(|(_, p)| p.clone())
    })
}

/// Font sources of the running conversion (see [`import_with`]).
pub(crate) fn extra_font_sources() -> Vec<std::path::PathBuf> {
    FONT_SOURCES.with(|f| f.borrow().clone())
}

/// Where fonts that are not installed may be located: next to the theme file, in its subfolders
/// `font`/`fonts` and the self-chosen files.
fn font_sources(path: &Path, extras: &Extras) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Some(dir) = path.parent().filter(|_| path.is_file()).or(Some(path)) {
        for sub in ["", "font", "fonts", "Font", "Fonts"] {
            let d = if sub.is_empty() {
                dir.to_path_buf()
            } else {
                dir.join(sub)
            };
            if d.is_dir() && !v.contains(&d) {
                v.push(d);
            }
        }
        // Shared folder: package/theme/x.turtheme next to package/fonts/, also with subfolders.
        for base in [Some(dir), dir.parent()].into_iter().flatten() {
            for sub in ["font", "fonts"] {
                let d = base.join(sub);
                if !d.is_dir() {
                    continue;
                }
                let inner = std::fs::read_dir(&d).into_iter().flatten().flatten();
                let inner = inner.map(|e| e.path()).filter(|p| p.is_dir()).take(64);
                for d in std::iter::once(d.clone()).chain(inner) {
                    if !v.contains(&d) {
                        v.push(d);
                    }
                }
            }
        }
    }
    v.extend(extras.fonts.iter().cloned());
    v
}

pub fn import(path: &Path) -> Result<Imported, ConvertError> {
    import_with(path, &Extras::default())
}

/// Like [`import`], with self-chosen background video and fonts.
pub fn import_with(path: &Path, extras: &Extras) -> Result<Imported, ConvertError> {
    FONT_SOURCES.with(|f| *f.borrow_mut() = font_sources(path, extras));
    FONT_FOR.with(|f| *f.borrow_mut() = extras.font_for.clone());
    let r = import_inner(path, extras);
    FONT_SOURCES.with(|f| f.borrow_mut().clear());
    FONT_FOR.with(|f| f.borrow_mut().clear());
    r
}

fn import_inner(path: &Path, extras: &Extras) -> Result<Imported, ConvertError> {
    let format = detect(path).ok_or(ConvertError::Unknown)?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Theme".into());
    let read = || -> Result<Vec<u8>, ConvertError> {
        let len = std::fs::metadata(path)
            .map_err(|e| ConvertError::Io(e.to_string()))?
            .len();
        if len > nrbf::MAX_INPUT as u64 {
            return Err(ConvertError::TooLarge);
        }
        std::fs::read(path).map_err(|e| ConvertError::Io(e.to_string()))
    };
    let mut out = match format {
        Format::Turtheme => {
            turzx::import_turtheme_full(&read()?, &stem, Some(path), extras.video.as_deref())?
        }
        Format::TurzxData => turzx::import_data(&read()?, &stem)?,
        Format::TuringYaml => {
            let p = if path.is_dir() {
                path.join("theme.yaml")
            } else {
                path.to_path_buf()
            };
            turing::import(&p)?
        }
        Format::LibrePanel | Format::Bezel => jsonthemes::import(path)?,
    };
    // Converted: when sharing, the original author is asked for.
    out.package.theme.meta.origin = format.name().to_string();
    out.package
        .validate()
        .map_err(|e| ConvertError::Theme(e.to_string()))?;
    Ok(out)
}

/// Write theme as turing-smart-screen theme into folder `dir`.
pub fn export_turing(pkg: &Package, dir: &Path) -> Result<Report, ConvertError> {
    turing::export(pkg, dir)
}

/// Write theme as TURZX theme (`.turtheme`) into file `out`.
pub fn export_turzx(pkg: &Package, out: &Path) -> Result<Report, ConvertError> {
    turzx_export::export(pkg, out)
}

/// Write theme as libre-panel theme into folder `dir`.
pub fn export_libre_panel(pkg: &Package, dir: &Path) -> Result<Report, ConvertError> {
    jsonexport::export_libre_panel(pkg, dir)
}

/// Write theme as Bezel theme (`.bezeltheme`, otherwise folder).
pub fn export_bezel(pkg: &Package, out: &Path) -> Result<Report, ConvertError> {
    jsonexport::export_bezel(pkg, out)
}

/// Example values for preview images (same everywhere, so images are comparable).
pub fn sample_values() -> de_sensors::Readings {
    let mut v = de_sensors::Readings::new();
    for (k, x) in [
        ("cpu.load", 42.0),
        ("cpu.clock", 4200.0),
        ("cpu.temp", 62.0),
        ("cpu.power", 65.0),
        ("gpu.load", 63.0),
        ("gpu.temp", 58.0),
        ("gpu.clock", 1800.0),
        ("gpu.fan", 40.0),
        ("gpu.fan.rpm", 1400.0),
        ("gpu.power", 120.0),
        ("gpu.vram.used", 4.0e9),
        ("gpu.vram.total", 8.0e9),
        ("mem.load", 55.0),
        ("mem.used", 8.8e9),
        ("mem.total", 16.0e9),
        ("disk.C.load", 71.0),
        ("disk.C.used", 350.0e9),
        ("disk.C.free", 150.0e9),
        ("disk.C.total", 500.0e9),
        ("net.up", 120_000.0),
        ("net.down", 2_400_000.0),
        ("uptime", 18_000.0),
        ("cpu.fan", 1200.0),
        ("cpu.fan.percent", 45.0),
        ("cpu.voltage", 1.25),
        ("gpu.voltage", 0.95),
        ("gpu.vram.load", 50.0),
        ("mem.free", 7.2e9),
        ("audio.volume", 60.0),
        ("game.fps", 144.0),
        ("input.apm", 180.0),
        ("weather.temp", 18.0),
        ("weather.feels", 17.0),
        ("weather.humidity", 60.0),
        ("weather.wind", 12.0),
    ] {
        v.insert(k.into(), x);
    }
    // Cores, drives and mainboard fans, so that these values show something too.
    for n in 0..16 {
        v.insert(format!("cpu.core.{n}.load"), 20.0 + (n * 7 % 60) as f64);
    }
    for n in 0..8 {
        v.insert(format!("drive.{n}.temp"), 38.0 + n as f64);
    }
    for n in 1..=de_sensors::BOARD_FANS {
        v.insert(format!("board.fan.{n}"), 900.0 + 100.0 * n as f64);
    }
    v
}
