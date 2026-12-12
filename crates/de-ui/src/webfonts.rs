// SPDX-License-Identifier: GPL-3.0-or-later
//! Fehlende Schriften aus dem Internet: Fontsource (api.fontsource.org), dort gibt es nur frei
//! lizenzierte Schriften (OFL, Apache u. a.), darunter alle von Google Fonts.
//!
//! Gesucht wird nach dem Familiennamen. Geladen werden normal und fett (oder die nächsten
//! Stärken) als TTF in einen Zwischenspeicher (`<Konfig>/font-cache/`), damit jede Schrift nur
//! einmal aus dem Netz kommt. Gesendet wird nur der Name der Schrift.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const API: &str = "https://api.fontsource.org/v1/fonts";
/// Höchstens so groß darf eine Antwort bzw. Schriftdatei sein.
const MAX_JSON: usize = 2 * 1024 * 1024;
const MAX_FONT: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
struct Summary {
    id: String,
    family: String,
}

#[derive(Deserialize)]
struct Font {
    id: String,
    #[serde(rename = "defSubset", default)]
    def_subset: String,
    #[serde(default)]
    license: String,
    /// Stärke → Stil → Subset → { url: { ttf, woff2, … } }
    #[serde(default)]
    variants: BTreeMap<String, BTreeMap<String, BTreeMap<String, Variant>>>,
}

#[derive(Deserialize)]
struct Variant {
    url: BTreeMap<String, String>,
}

/// Was für eine Familie gefunden wurde.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub files: Vec<PathBuf>,
    /// Lizenz laut Fontsource (z. B. `OFL-1.1`).
    pub license: String,
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Fontsource-Kennung zur Familie (Groß/klein egal), sonst `None`.
fn find_id(family: &str) -> Result<Option<String>, String> {
    let body = crate::store::get(&format!("{API}?family={}", encode(family.trim())), MAX_JSON)?;
    let list: Vec<Summary> = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .find(|s| s.family.trim().eq_ignore_ascii_case(family.trim()))
        .map(|s| s.id))
}

/// TTF-Adressen für normal (400) und fett (700), sonst die nächstgelegenen Stärken; nur
/// aufrechter Stil, Standard-Subset (sonst `latin`, sonst das erste).
fn pick_urls(f: &Font) -> Vec<(u32, String)> {
    let weights: Vec<u32> = f.variants.keys().filter_map(|w| w.parse().ok()).collect();
    let nearest = |want: u32| weights.iter().copied().min_by_key(|w| w.abs_diff(want));
    let mut out: Vec<(u32, String)> = Vec::new();
    for want in [400, 700] {
        let Some(w) = nearest(want) else { continue };
        if out.iter().any(|(x, _)| *x == w) {
            continue;
        }
        let Some(styles) = f.variants.get(&w.to_string()) else {
            continue;
        };
        let Some(subsets) = styles.get("normal").or_else(|| styles.values().next()) else {
            continue;
        };
        let v = subsets
            .get(&f.def_subset)
            .or_else(|| subsets.get("latin"))
            .or_else(|| subsets.values().next());
        if let Some(url) = v.and_then(|v| v.url.get("ttf")) {
            out.push((w, url.clone()));
        }
    }
    out
}

fn safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect()
}

/// Schrift suchen und laden. `Ok(None)`: gibt es dort nicht. `Err`: Netz- oder Serverfehler.
pub fn fetch(family: &str, cache: &Path) -> Result<Option<Found>, String> {
    let Some(id) = find_id(family)? else {
        return Ok(None);
    };
    let body = crate::store::get(&format!("{API}/{}", encode(&id)), MAX_JSON)?;
    let font: Font = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let dir = cache.join(safe(&font.id));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for (w, url) in pick_urls(&font) {
        // Nur Dateien vom CDN, das Fontsource angibt.
        if !url.starts_with("https://cdn.jsdelivr.net/") {
            continue;
        }
        let path = dir.join(format!("{}-{w}.ttf", safe(&font.id)));
        if !path.is_file() {
            let bytes = crate::store::get(&url, MAX_FONT)?;
            if de_convert::vendor::font_names(&bytes).is_none() {
                continue;
            }
            std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        }
        files.push(path);
    }
    Ok((!files.is_empty()).then_some(Found {
        files,
        license: font.license,
    }))
}

/// Schon geladene Dateien einer Familie im Zwischenspeicher (ohne Netz).
pub fn cached(family: &str, cache: &Path) -> Vec<PathBuf> {
    let want = family.trim().to_lowercase();
    let Ok(dirs) = std::fs::read_dir(cache) else {
        return Vec::new();
    };
    let fonts =
        de_convert::vendor::scan_fonts(&dirs.flatten().map(|d| d.path()).collect::<Vec<_>>());
    // Normal und fett, beide über ihren Namen.
    let mut out: Vec<PathBuf> = Vec::new();
    for bold in [false, true] {
        if let Some(f) = de_convert::vendor::find_font(&fonts, &want, bold)
            && !out.contains(&f.path)
        {
            out.push(f.path.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_regular_and_bold_ttf() {
        let json = r#"{"id":"orbitron","family":"Orbitron","defSubset":"latin","license":"OFL-1.1",
          "variants":{
            "400":{"normal":{"latin":{"url":{"ttf":"https://cdn.jsdelivr.net/a-400.ttf","woff2":"x"}}}},
            "600":{"normal":{"latin":{"url":{"ttf":"https://cdn.jsdelivr.net/a-600.ttf"}}}},
            "900":{"normal":{"latin":{"url":{"ttf":"https://cdn.jsdelivr.net/a-900.ttf"}}}}}}"#;
        let f: Font = serde_json::from_str(json).unwrap();
        let urls = pick_urls(&f);
        assert_eq!(urls[0], (400, "https://cdn.jsdelivr.net/a-400.ttf".into()));
        // 700 fehlt: 600 liegt näher als 900
        assert_eq!(urls[1].0, 600);
        assert_eq!(f.license, "OFL-1.1");
    }

    /// Echte Abfrage (Netz): `cargo test -p de-ui webfonts -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_lookup() {
        let dir = std::env::temp_dir().join("de-webfont-test");
        for fam in [
            "Orbitron",
            "Share Tech Mono",
            "DS-Digital",
            "Square Sans Serif 7",
        ] {
            let r = fetch(fam, &dir);
            println!("{fam}: {r:?}");
            if let Ok(Some(f)) = &r {
                assert_eq!(cached(fam, &dir).len(), f.files.len());
            }
        }
        assert!(matches!(fetch("Orbitron", &dir), Ok(Some(_))));
    }

    #[test]
    fn family_names_are_url_encoded() {
        assert_eq!(encode("Square Sans Serif 7"), "Square%20Sans%20Serif%207");
        assert_eq!(encode("Ä&b"), "%C3%84%26b");
    }
}
