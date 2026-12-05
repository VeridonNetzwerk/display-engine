// SPDX-License-Identifier: GPL-3.0-or-later
//! Gemeinsame Bausteine der Importe: Pixel in Anteile, Bilder, Schriften, Farben.

use crate::report::Report;
use de_theme::Package;
use de_theme::edit;
use de_theme::model::{Align, Layer, Rect, TextStyle, ValueFormat};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// Größte Bildkante, die übernommen wird.
const MAX_IMAGE_SIDE: u32 = 8192;

pub struct Builder {
    pub pkg: Package,
    pub report: Report,
    pub w: f32,
    pub h: f32,
    fonts: Option<Vec<String>>,
    /// Ordner mit Schriften der Hersteller-App (nur auf diesem PC, z. B. `C:\TURZX\fonts`).
    pub font_dirs: Vec<PathBuf>,
    vendor_fonts: Option<Vec<crate::vendor::FontFile>>,
    /// Schriftdatei → Asset im Theme (jede Datei nur einmal einpacken).
    packed_fonts: HashMap<PathBuf, Option<String>>,
}

impl Builder {
    pub fn new(width: u32, height: u32, name: &str) -> Self {
        let mut theme = edit::blank(width, height, name);
        theme.layers.clear();
        Builder {
            pkg: Package {
                theme,
                assets: BTreeMap::new(),
            },
            report: Report::default(),
            w: width as f32,
            h: height as f32,
            fonts: None,
            font_dirs: Vec::new(),
            vendor_fonts: None,
            packed_fonts: HashMap::new(),
        }
    }

    /// Schrift aus dem Ordner der Hersteller-App ins Theme packen. Gibt den Asset-Namen zurück.
    fn vendor_font(&mut self, family: &str, bold: bool) -> Option<String> {
        if self.font_dirs.is_empty() {
            return None;
        }
        let dirs = self.font_dirs.clone();
        let fonts = self
            .vendor_fonts
            .get_or_insert_with(|| crate::vendor::scan_fonts(&dirs));
        let path = crate::vendor::find_font(fonts, alias(family), bold)?
            .path
            .clone();
        if let Some(done) = self.packed_fonts.get(&path) {
            return done.clone();
        }
        let asset = std::fs::read(&path)
            .ok()
            .filter(|b| ab_glyph::FontVec::try_from_vec(b.clone()).is_ok())
            .and_then(|b| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "schrift.ttf".into());
                edit::import_asset(&mut self.pkg, &name, b).ok()
            });
        self.packed_fonts.insert(path, asset.clone());
        asset
    }

    /// Pixel-Rechteck in Leinwandanteile.
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect {
            x: x / self.w,
            y: y / self.h,
            w: w.max(1.0) / self.w,
            h: h.max(1.0) / self.h,
        }
    }

    /// Schriftgröße in Pixeln (Em-Höhe) als Anteil der Leinwandhöhe.
    pub fn size(&self, px: f32) -> f32 {
        (px / self.h).clamp(0.005, 1.0)
    }

    pub fn full(&self) -> usize {
        self.pkg.theme.layers.len()
    }

    /// Ebene anhängen, solange die Obergrenze nicht erreicht ist.
    pub fn push(&mut self, l: Layer) -> bool {
        if self.pkg.theme.layers.len() >= de_theme::package::MAX_LAYERS {
            return false;
        }
        self.pkg.theme.layers.push(l.into());
        true
    }

    /// Bild prüfen (Format, Größe) und als Asset ablegen. Gibt Namen und Pixelgröße zurück.
    pub fn image(&mut self, name: &str, bytes: &[u8]) -> Option<(String, u32, u32)> {
        let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let (w, h) = reader.into_dimensions().ok()?;
        if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
            return None;
        }
        // Einmal ganz dekodieren: kaputte Bilder gar nicht erst übernehmen.
        image::load_from_memory(bytes).ok()?;
        let n = edit::import_asset(&mut self.pkg, name, bytes.to_vec()).ok()?;
        Some((n, w, h))
    }

    /// Schriftfamilie suchen. Fehlt sie auf diesem PC, kommt Segoe UI (Rückgabe `false`).
    pub fn font(&mut self, family: &str) -> (String, bool) {
        let fams = self.fonts.get_or_insert_with(|| {
            // Familien („Segoe UI“) und volle Namen mit Schnitt („Yu Gothic Light“).
            let mut v = de_theme::font::families();
            v.extend(de_theme::font::full_names());
            v
        });
        let want = alias(family);
        if let Some(f) = fams.iter().find(|f| f.eq_ignore_ascii_case(want)) {
            return (f.clone(), true);
        }
        // Schnitt einer variablen Schrift (z. B. „Bahnschrift SemiBold“).
        if de_theme::font::has_instance(want) {
            return (want.to_string(), true);
        }
        ("Segoe UI".into(), false)
    }

    /// Textstil mit Schriftsuche; meldet eine ersetzte Schrift im Bericht.
    pub fn style(
        &mut self,
        family: &str,
        bold: bool,
        px: f32,
        color: [u8; 4],
        align: Align,
        approx: &mut Vec<(String, String)>,
    ) -> TextStyle {
        let (mut font, mut found) = self.font(family);
        if !found && let Some(asset) = self.vendor_font(family, bold) {
            font = asset;
            found = true;
        }
        if !found {
            approx.push((
                format!("Schrift „{family}“ fehlt auf diesem PC, Ersatz: Segoe UI"),
                format!("font \"{family}\" is not installed, using Segoe UI"),
            ));
        }
        TextStyle {
            font,
            bold,
            size: self.size(px),
            color: crate::colors::hex(color),
            align,
            gdi: false,
        }
    }

    /// Rechteck für eine Textzeile, die an `x` links/mittig/rechts und oben an `y` hängt.
    pub fn text_rect(&self, x: f32, y: f32, px: f32, align: Align, line: f32) -> Rect {
        let h = px * line;
        let (left, width) = match align {
            Align::Left => (x, (self.w - x).max(px)),
            Align::Right => (0.0, x.max(px)),
            Align::Center => {
                let half = x.min(self.w - x).max(px / 2.0);
                (x - half, half * 2.0)
            }
        };
        self.rect(left, y, width, h)
    }

    /// Element im Bericht eintragen: übernommen oder (mit Gründen) angenähert.
    pub fn result(&mut self, element: &str, reasons: Vec<(String, String)>) {
        if reasons.is_empty() {
            self.report.taken(element);
        } else {
            let de: Vec<&str> = reasons.iter().map(|r| r.0.as_str()).collect();
            let en: Vec<&str> = reasons.iter().map(|r| r.1.as_str()).collect();
            self.report.approx(element, &de.join("; "), &en.join("; "));
        }
    }

    pub fn finish(mut self) -> (Package, Report) {
        edit::prune_assets(&mut self.pkg);
        (self.pkg, self.report)
    }
}

/// Chinesische Namen gängiger Schriften auf die Windows-Familiennamen abbilden.
fn alias(name: &str) -> &str {
    match name.trim() {
        "微软雅黑" => "Microsoft YaHei",
        "微软雅黑 Light" => "Microsoft YaHei Light",
        "黑体" => "SimHei",
        "宋体" => "SimSun",
        "新宋体" => "NSimSun",
        "楷体" => "KaiTi",
        "仿宋" => "FangSong",
        "等线" => "DengXian",
        "微软正黑体" => "Microsoft JhengHei",
        n => n,
    }
}

/// Zahlenausgabe für einen Sensor. Mit Einheit: unsere Einheit. Ohne Einheit: nur die Zahl
/// in der Größe, die solche Themes meist auf den Hintergrund malen (MB, KB/s).
/// Zweiter Wert `false`: weicht vermutlich vom Original ab.
pub fn value_format(sensor: &str, show_unit: bool) -> (ValueFormat, bool) {
    use de_sensors::Unit;
    match de_sensors::unit_of(sensor) {
        _ if show_unit => (ValueFormat::ValueUnit, true),
        Some(Unit::Bytes) => (ValueFormat::Mb, false),
        Some(Unit::BytesPerSec) => (ValueFormat::KbS, false),
        Some(Unit::Seconds) => (ValueFormat::ValueUnit, false),
        _ => (ValueFormat::Value, true),
    }
}

/// Üblicher Wertebereich für Balken und Ringe.
pub fn range_of(sensor: &str) -> (f64, f64) {
    use de_sensors::Unit;
    match de_sensors::unit_of(sensor) {
        Some(Unit::Mhz) => (0.0, 5000.0),
        Some(Unit::Rpm) => (0.0, 3000.0),
        Some(Unit::Watt) => (0.0, 300.0),
        Some(Unit::Fps) => (0.0, 240.0),
        Some(Unit::BytesPerSec) => (0.0, 12_500_000.0),
        _ => (0.0, 100.0),
    }
}
