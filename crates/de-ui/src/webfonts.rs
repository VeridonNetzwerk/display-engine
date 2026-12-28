// SPDX-License-Identifier: GPL-3.0-or-later
//! Missing fonts from the internet: Fontsource (api.fontsource.org), where only freely licensed
//! fonts are available (OFL, Apache, etc.), including all of Google Fonts.
//!
//! The search is done by family name. Normal and bold (or the nearest weights) are loaded as TTF
//! into an intermediate cache (`<Konfig>/font-cache/`), so that each font is only fetched from the
//! network once. Only the name of the font is sent.
//!
//! If the font is not available there, its page is looked up on dafont.com (only the font page,
//! which may be fetched according to robots.txt). The Display Engine loads nothing from there:
//! `dl.dafont.com` prohibits automated fetches. The user opens the page in the browser, downloads
//! the ZIP themselves and selects it ([`unpack_zip`]).

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const API: &str = "https://api.fontsource.org/v1/fonts";
/// Maximum size an answer or font file may have.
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
    /// Weight → Style → Subset → { url: { ttf, woff2, … } }
    #[serde(default)]
    variants: BTreeMap<String, BTreeMap<String, BTreeMap<String, Variant>>>,
}

#[derive(Deserialize)]
struct Variant {
    url: BTreeMap<String, String>,
}

/// What family was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub files: Vec<PathBuf>,
    /// License according to Fontsource (e.g. `OFL-1.1`).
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

/// Fontsource identifier for the family (case irrelevant), otherwise `None`.
fn find_id(family: &str) -> Result<Option<String>, String> {
    let body = crate::store::get(&format!("{API}?family={}", encode(family.trim())), MAX_JSON)?;
    let list: Vec<Summary> = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .find(|s| s.family.trim().eq_ignore_ascii_case(family.trim()))
        .map(|s| s.id))
}

/// TTF addresses for normal (400) and bold (700), otherwise the nearest weights; upright style
/// only, standard subset (otherwise `latin`, otherwise the first one).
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

/// Search for and load a font. `Ok(None)`: not available there. `Err`: network or server error.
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
        // Only files from the CDN that Fontsource specifies.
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

/// Already loaded files of a family in the cache (without network).
pub fn cached(family: &str, cache: &Path) -> Vec<PathBuf> {
    let want = family.trim().to_lowercase();
    let Ok(dirs) = std::fs::read_dir(cache) else {
        return Vec::new();
    };
    let fonts =
        de_convert::vendor::scan_fonts(&dirs.flatten().map(|d| d.path()).collect::<Vec<_>>());
    // Normal and bold, both by their name.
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

/// Font page on dafont.com with the license stated there (only a notice from dafont).
#[derive(Debug, Clone, PartialEq)]
pub struct Dafont {
    pub page: String,
    pub license: String,
}

/// Page name on dafont: lowercase, everything except letters/digits becomes `-`.
fn dafont_slug(family: &str) -> String {
    let mut s = String::new();
    for c in family.trim().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    s.trim_matches('-').to_string()
}

/// License from a dafont font page (text of the link to `faq.php#copyright`).
fn dafont_license(html: &str) -> Option<String> {
    if !html.contains("dl.dafont.com/dl/?f=") {
        return None;
    }
    let l = html
        .split("faq.php#copyright\">")
        .nth(1)
        .and_then(|r| r.split('<').next())
        .unwrap_or("")
        .trim();
    Some(l.chars().take(60).collect())
}

/// Search for a font page on dafont.com. `Ok(None)`: not available there.
pub fn dafont(family: &str) -> Result<Option<Dafont>, String> {
    let slug = dafont_slug(family);
    if slug.is_empty() {
        return Ok(None);
    }
    let page = format!("https://www.dafont.com/{slug}.font");
    let (status, body) = crate::store::request("GET", &page, &[], None, MAX_JSON)?;
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(format!("dafont responds with {status}"));
    }
    Ok(dafont_license(&String::from_utf8_lossy(&body)).map(|license| Dafont { page, license }))
}

/// Unpack fonts (TTF, OTF, TTC) from a ZIP into `cache/zip-<Name>/`. Only file names (no paths from
/// the archive), each at most 16 MB.
pub fn unpack_zip(zip: &Path, cache: &Path) -> Result<Vec<PathBuf>, String> {
    use std::io::Read;
    let f = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut a = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let stem = zip
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let dir = cache.join(format!("zip-{}", safe(&stem)));
    let mut out = Vec::new();
    for i in 0..a.len().min(500) {
        let mut e = a.by_index(i).map_err(|e| e.to_string())?;
        if !e.is_file() || e.size() > MAX_FONT as u64 {
            continue;
        }
        let name = e
            .name()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc")) {
            continue;
        }
        let mut bytes = Vec::new();
        (&mut e)
            .take(MAX_FONT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > MAX_FONT || de_convert::vendor::font_names(&bytes).is_none() {
            continue;
        }
        let ext = &lower[lower.rfind('.').unwrap_or(0)..];
        let base = &name[..name.len() - ext.len()];
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}{ext}", safe(base)));
        std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        out.push(path);
    }
    Ok(out)
}

/// Matching file for a family under `files` (normal preferred), otherwise the first one.
pub fn best_for(family: &str, files: &[PathBuf]) -> Option<PathBuf> {
    let fonts = de_convert::vendor::scan_fonts(files);
    de_convert::vendor::find_font(&fonts, &family.trim().to_lowercase(), false)
        .map(|f| f.path.clone())
        .or_else(|| files.first().cloned())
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
        // 700 missing: 600 is closer than 900
        assert_eq!(urls[1].0, 600);
        assert_eq!(f.license, "OFL-1.1");
    }

    /// Real query (network): `cargo test -p de-ui webfonts -- --ignored --nocapture`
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
            println!("{fam}: {r:?} / dafont: {:?}", dafont(fam));
            if let Ok(Some(f)) = &r {
                assert_eq!(cached(fam, &dir).len(), f.files.len());
            }
        }
        assert!(matches!(fetch("Orbitron", &dir), Ok(Some(_))));
    }

    #[test]
    fn dafont_page_names_and_license() {
        assert_eq!(dafont_slug("DS-Digital"), "ds-digital");
        assert_eq!(dafont_slug("Square Sans Serif 7"), "square-sans-serif-7");
        assert_eq!(dafont_slug("  "), "");
        let html = r#"<a href="./faq.php#copyright">100% Free</a></div><div class="dlbox"><a class="dl" href="//dl.dafont.com/dl/?f=x">"#;
        assert_eq!(dafont_license(html).as_deref(), Some("100% Free"));
        // Page without download (e.g. search): no font
        assert_eq!(dafont_license("<html>nichts</html>"), None);
    }

    #[test]
    fn zip_gives_only_font_files_without_paths() {
        use std::io::Write;
        let dir = std::env::temp_dir().join("de-zip-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let font = std::fs::read(r"C:\Windows\Fonts\arial.ttf").unwrap();
        let zp = dir.join("Pack.ZIP");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("../../evil/Arial.TTF", o).unwrap();
        z.write_all(&font).unwrap();
        z.start_file("README.TXT", o).unwrap();
        z.write_all(b"hi").unwrap();
        z.start_file("Fake.TTF", o).unwrap();
        z.write_all(b"not a font").unwrap();
        z.finish().unwrap();
        let files = unpack_zip(&zp, &dir.join("cache")).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].starts_with(dir.join("cache").join("zip-Pack")));
        assert_eq!(best_for("Arial", &files), Some(files[0].clone()));
    }

    #[test]
    fn family_names_are_url_encoded() {
        assert_eq!(encode("Square Sans Serif 7"), "Square%20Sans%20Serif%207");
        assert_eq!(encode("Ä&b"), "%C3%84%26b");
    }
}
