// SPDX-License-Identifier: GPL-3.0-or-later
//! Schriften: aus Windows (über die Liste in der Registry) oder aus dem Theme (`assets/…`).
//! Display Engine liefert selbst keine Schrift mit.
//!
//! `ab_glyph` liest Zeichen erst beim Zeichnen aus der Datei. Eine Schrift kostet so etwa
//! ihre Dateigröße an Speicher (Segoe UI: knapp 1 MB) statt über 20 MB vorbereiteter Zeichen.

use ab_glyph::FontVec as Font;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Lädt Schriften einmal und behält sie.
#[derive(Default)]
pub struct FontBook {
    fonts: HashMap<(String, bool), Option<Arc<Font>>>,
    /// Name (klein, ohne „(TrueType)“) → Datei, aus der Registry.
    system: Option<HashMap<String, PathBuf>>,
}

impl FontBook {
    /// Schrift für `family` (fett oder normal). Fällt auf Segoe UI und dann Arial zurück.
    pub fn get(
        &mut self,
        family: &str,
        bold: bool,
        assets: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Option<Arc<Font>> {
        let key = (family.to_string(), bold);
        if let Some(f) = self.fonts.get(&key) {
            return f.clone();
        }
        let font = if family.starts_with("assets/") {
            assets(family).and_then(|b| parse(&b))
        } else {
            self.system_font(family, bold)
                .or_else(|| self.system_font("Segoe UI", bold))
                .or_else(|| self.system_font("Arial", bold))
        };
        self.fonts.insert(key, font.clone());
        font
    }

    /// Maße der Schrift, die `get` für diese Familie liefert (Anteile der Em-Höhe).
    pub fn metrics(
        &mut self,
        family: &str,
        bold: bool,
        assets: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Option<Metrics> {
        let font = self.get(family, bold, assets)?;
        Metrics::of(font.as_slice())
    }

    fn system_font(&mut self, family: &str, bold: bool) -> Option<Arc<Font>> {
        let map = self.system.get_or_insert_with(system_fonts);
        let f = family.to_lowercase();
        let path = if bold {
            map.get(&format!("{f} bold"))
                .or_else(|| map.get(&format!("{f} semibold")))
        } else {
            map.get(&f).or_else(|| map.get(&format!("{f} regular")))
        }
        .or_else(|| map.get(&f));
        if let Some(path) = path {
            let bytes = std::fs::read(path).ok()?;
            return parse(&bytes);
        }
        // Schnitt einer variablen Schrift, z. B. „Bahnschrift SemiBold“ (eine Datei, viele Schnitte).
        let (base, axes) = instance(family)?;
        let path = map.get(&base.to_lowercase())?;
        let bytes = std::fs::read(path).ok()?;
        let mut font = Font::try_from_vec(bytes).ok()?;
        use ab_glyph::VariableFont;
        let known: Vec<[u8; 4]> = font.variations().iter().map(|a| a.tag).collect();
        if !known.contains(b"wght") {
            return None;
        }
        for (tag, v) in axes {
            if known.contains(&tag) {
                font.set_variation(&tag, v);
            }
        }
        Some(Arc::new(font))
    }
}

/// Achse einer variablen Schrift (z. B. `wght`) und ihr Wert.
pub type Axis = ([u8; 4], f32);

/// Grundfamilie und Achsenwerte für einen Schnittnamen wie „Bahnschrift SemiBold Condensed“
/// (Stärke `wght`, Breite `wdth`). `None`, wenn der Name keinen Schnitt nennt.
pub fn instance(name: &str) -> Option<(String, Vec<Axis>)> {
    const WEIGHTS: [(&str, f32); 13] = [
        ("thin", 100.0),
        ("extralight", 200.0),
        ("ultralight", 200.0),
        ("light", 300.0),
        ("semilight", 350.0),
        ("regular", 400.0),
        ("medium", 500.0),
        ("semibold", 600.0),
        ("demibold", 600.0),
        ("bold", 700.0),
        ("extrabold", 800.0),
        ("black", 900.0),
        ("heavy", 900.0),
    ];
    const WIDTHS: [(&str, f32); 2] = [("condensed", 75.0), ("semicondensed", 87.5)];
    let mut words: Vec<&str> = name.split_whitespace().collect();
    let mut axes = Vec::new();
    if let Some(last) = words.last()
        && let Some((_, v)) = WIDTHS.iter().find(|(w, _)| last.eq_ignore_ascii_case(w))
    {
        axes.push((*b"wdth", *v));
        words.pop();
    }
    if let Some(last) = words.last()
        && let Some((_, v)) = WEIGHTS.iter().find(|(w, _)| last.eq_ignore_ascii_case(w))
    {
        axes.push((*b"wght", *v));
        words.pop();
    }
    (!axes.is_empty() && !words.is_empty()).then(|| (words.join(" "), axes))
}

/// Gibt es diesen Schnitt einer installierten variablen Schrift (z. B. „Bahnschrift SemiBold“)?
pub fn has_instance(name: &str) -> bool {
    let Some((base, _)) = instance(name) else {
        return false;
    };
    let map = system_fonts();
    let Some(path) = map.get(&base.to_lowercase()) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    ttf_parser::Face::parse(&bytes, 0).is_ok_and(|f| {
        f.variation_axes()
            .into_iter()
            .any(|a| a.tag == ttf_parser::Tag::from_bytes(b"wght"))
    })
}

/// Senkrechte Maße einer Schrift als Anteil der Em-Höhe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// Oberlänge, wie Display Engine sie beim Zeichnen nutzt.
    pub ascent: f32,
    /// Unterlänge (negativ), wie Display Engine sie beim Zeichnen nutzt.
    pub descent: f32,
    /// Oberlänge, die Windows (GDI+) für den Zeilenkasten nimmt (OS/2 `usWinAscent`).
    pub win_ascent: f32,
    /// Unterlänge für den Windows-Zeilenkasten (OS/2 `usWinDescent`, positiv).
    pub win_descent: f32,
}

impl Metrics {
    /// Maße aus einer Schriftdatei (bei Sammlungen die erste Schrift, wie beim Laden).
    pub fn of(bytes: &[u8]) -> Option<Self> {
        let face = ttf_parser::Face::parse(bytes, 0).ok()?;
        let em = face.units_per_em() as f32;
        if em <= 0.0 {
            return None;
        }
        let win = face
            .tables()
            .os2
            .map(|o| o.windows_ascender())
            .filter(|v| *v > 0)
            .unwrap_or(face.ascender());
        let win_down = face
            .tables()
            .os2
            .map(|o| o.windows_descender().unsigned_abs())
            .filter(|v| *v > 0)
            .unwrap_or(face.descender().unsigned_abs());
        Some(Self {
            ascent: face.ascender() as f32 / em,
            descent: face.descender() as f32 / em,
            win_ascent: win as f32 / em,
            win_descent: win_down as f32 / em,
        })
    }
}

/// Schriftfamilien, die in Windows installiert sind (sortiert, ohne Schnitte wie „Bold“).
pub fn families() -> Vec<String> {
    let mut v: Vec<String> = registry_fonts()
        .into_iter()
        .flat_map(|(name, _)| {
            name.split(" & ")
                .map(family_of)
                .filter(|f| !f.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    v.sort_by_key(|f| f.to_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

/// Vollständige Namen installierter Schriften samt Schnitt (z. B. „Yu Gothic Light“), so wie
/// sie auch in Themes stehen dürfen.
pub fn full_names() -> Vec<String> {
    let mut v: Vec<String> = registry_fonts()
        .into_iter()
        .flat_map(|(name, _)| {
            name.trim_end_matches(" (TrueType)")
                .trim_end_matches(" (OpenType)")
                .split(" & ")
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    v.sort_by_key(|f| f.to_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

/// Familienname aus einem Registry-Namen: „Segoe UI Semibold Italic (TrueType)“ → „Segoe UI“.
pub fn family_of(name: &str) -> String {
    const STYLES: [&str; 16] = [
        "italic",
        "oblique",
        "bold",
        "semibold",
        "demibold",
        "light",
        "semilight",
        "extralight",
        "ultralight",
        "black",
        "heavy",
        "medium",
        "thin",
        "regular",
        "condensed",
        "variable",
    ];
    let mut n = name
        .trim()
        .trim_end_matches(" (TrueType)")
        .trim_end_matches(" (OpenType)")
        .trim()
        .to_string();
    while let Some((head, last)) = n.rsplit_once(' ') {
        if !STYLES.contains(&last.to_lowercase().as_str()) {
            break;
        }
        n = head.trim_end().to_string();
    }
    n
}

fn parse(bytes: &[u8]) -> Option<Arc<Font>> {
    Font::try_from_vec(bytes.to_vec()).ok().map(Arc::new)
}

fn system_fonts() -> HashMap<String, PathBuf> {
    registry_fonts()
        .into_iter()
        .flat_map(|(n, p)| {
            // „Microsoft YaHei & Microsoft YaHei UI (TrueType)“ → beide Namen.
            let clean = n
                .trim_end_matches(" (TrueType)")
                .trim_end_matches(" (OpenType)")
                .to_lowercase();
            clean
                .split(" & ")
                .map(|part| (part.trim().to_string(), p.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// (Name aus der Registry, Datei). Nutzer-Schriften zuerst, systemweite danach.
#[cfg(windows)]
fn registry_fonts() -> Vec<(String, PathBuf)> {
    use windows::Win32::System::Registry::*;
    use windows::core::{HSTRING, PWSTR};
    let windir = std::env::var_os("WINDIR").map_or(PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut out = Vec::new();
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
    // Nutzer-Schriften zuerst lesen; systemweite überschreiben bei gleichem Namen.
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        unsafe {
            let mut h = HKEY::default();
            if RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_READ, &mut h).is_err() {
                continue;
            }
            for i in 0..4096u32 {
                let mut name = [0u16; 512];
                let mut nlen = name.len() as u32;
                let mut data = [0u8; 1024];
                let mut dlen = data.len() as u32;
                let mut ty = 0u32;
                let r = RegEnumValueW(
                    h,
                    i,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut nlen,
                    None,
                    Some(&mut ty),
                    Some(data.as_mut_ptr()),
                    Some(&mut dlen),
                );
                if r.is_err() {
                    break;
                }
                // REG_SZ = 1
                if ty != 1 {
                    continue;
                }
                let n = String::from_utf16_lossy(&name[..nlen as usize]);
                let wide: Vec<u16> = data[..dlen as usize]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|&c| c != 0)
                    .collect();
                let file = String::from_utf16_lossy(&wide);
                let lower = file.to_lowercase();
                // .ttc: Sammlungen (z. B. Microsoft YaHei); gelesen wird die erste Schrift darin.
                if !(lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc"))
                {
                    continue;
                }
                let path = if file.contains('\\') {
                    PathBuf::from(&file)
                } else {
                    windir.join("Fonts").join(&file)
                };
                out.push((n, path));
            }
            let _ = RegCloseKey(h);
        }
    }
    out
}

#[cfg(not(windows))]
fn registry_fonts() -> Vec<(String, PathBuf)> {
    Vec::new()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn variable_font_instances() {
        let (base, axes) = instance("Bahnschrift SemiBold Condensed").unwrap();
        assert_eq!(base, "Bahnschrift");
        assert_eq!(axes, vec![(*b"wdth", 75.0), (*b"wght", 600.0)]);
        assert_eq!(instance("Segoe UI"), None);
        assert_eq!(instance("Bold"), None);
        // Bahnschrift liegt jedem Windows 10/11 bei.
        if system_fonts().contains_key("bahnschrift") {
            assert!(has_instance("Bahnschrift SemiBold"));
            let mut b = FontBook::default();
            assert!(b.system_font("Bahnschrift SemiBold", false).is_some());
        }
    }

    #[test]
    fn finds_segoe_and_falls_back() {
        let mut b = FontBook::default();
        let none = |_: &str| None;
        assert!(b.get("Segoe UI", false, &none).is_some());
        assert!(b.get("Segoe UI", true, &none).is_some());
        // Unbekannte Familie: Ersatzschrift statt Fehler.
        assert!(b.get("Gibt Es Nicht 123", false, &none).is_some());
        // Schrift aus dem Theme, die fehlt.
        assert!(b.get("assets/fehlt.ttf", false, &none).is_none());
    }

    #[test]
    fn family_names_without_styles() {
        assert_eq!(family_of("Segoe UI Semibold Italic (TrueType)"), "Segoe UI");
        assert_eq!(family_of("Arial Bold (TrueType)"), "Arial");
        assert_eq!(family_of("Bahnschrift (TrueType)"), "Bahnschrift");
        let all = families();
        assert!(all.iter().any(|f| f == "Segoe UI"), "{all:?}");
        assert!(!all.iter().any(|f| f.ends_with(" Bold")));
    }
}
