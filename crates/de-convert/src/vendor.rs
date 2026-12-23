// SPDX-License-Identifier: GPL-3.0-or-later
//! Dateien aus dem Ordner der Hersteller-App, die ein Theme braucht: Schriften und die Größe
//! von Videos. Gelesen wird nur, was auf diesem PC schon liegt; Display Engine liefert keine
//! Herstellerdateien mit.

use std::path::{Path, PathBuf};

/// Größte Schriftdatei, die übernommen wird.
const MAX_FONT: u64 = 32 * 1024 * 1024;

/// Ordner der Hersteller-App, wenn die Theme-Datei in `…\theme\<größe>\` liegt.
pub fn app_dir(theme_file: &Path) -> Option<PathBuf> {
    let size_dir = theme_file.parent()?;
    let theme_dir = size_dir.parent()?;
    if !theme_dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("theme"))
    {
        return None;
    }
    theme_dir.parent().map(Path::to_path_buf)
}

/// Eine Schriftdatei mit ihren Namen (klein geschrieben).
#[derive(Debug, Clone)]
pub struct FontFile {
    pub path: PathBuf,
    names: Vec<String>,
    bold: bool,
    /// Familienname wie ihn Windows führt („Kumbh Sans Black“ statt „Kumbh Sans“)
    family: String,
    weight: u16,
    /// kursiv oder schmal/breit
    special: bool,
}

/// Liest die Namen aller Schriften (TTF, OTF, TTC) in `dirs` (Ordner oder Dateien). Kaputte
/// Dateien fehlen.
pub fn scan_fonts(dirs: &[PathBuf]) -> Vec<FontFile> {
    let mut out = Vec::new();
    for d in dirs {
        // Auch einzelne Schriftdateien (selbst ausgewählt).
        let paths: Vec<PathBuf> = if d.is_file() {
            vec![d.clone()]
        } else {
            match std::fs::read_dir(d) {
                Ok(entries) => entries.flatten().map(|e| e.path()).collect(),
                Err(_) => continue,
            }
        };
        for path in paths {
            let ext = path
                .extension()
                .map(|x| x.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_FONT {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if let Some((names, bold)) = font_names(&bytes) {
                let face = ttf_parser::Face::parse(&bytes, 0).ok();
                let family = face.as_ref().and_then(|f| {
                    f.names()
                        .into_iter()
                        .filter(|n| n.name_id == ttf_parser::name_id::FAMILY)
                        .find_map(|n| n.to_string())
                });
                out.push(FontFile {
                    path,
                    names,
                    bold,
                    family: family.unwrap_or_default().trim().to_lowercase(),
                    weight: face.as_ref().map_or(400, |f| f.weight().to_number()),
                    special: face
                        .is_some_and(|f| f.is_italic() || f.width() != ttf_parser::Width::Normal),
                });
            }
        }
    }
    out
}

/// Familien- und volle Namen einer Schrift, dazu ob sie fett ist.
pub fn font_names(bytes: &[u8]) -> Option<(Vec<String>, bool)> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    let mut names: Vec<String> = Vec::new();
    for n in face.names() {
        use ttf_parser::name_id::*;
        if ![FAMILY, FULL_NAME, TYPOGRAPHIC_FAMILY, POST_SCRIPT_NAME].contains(&n.name_id) {
            continue;
        }
        if let Some(s) = n.to_string() {
            let s = s.trim().to_lowercase();
            if !s.is_empty() && !names.contains(&s) {
                names.push(s);
            }
        }
    }
    (!names.is_empty()).then_some((names, face.is_bold()))
}

/// Passende Schrift für `family`: zuerst ein Name, der genau passt (bei gleichem Schnitt),
/// dann ein Name, der mit der Familie beginnt (z. B. „GeForce Bold“ für „GeForce“). Unter
/// mehreren gewinnt der Schnitt, der am nächsten an normal (400) bzw. fett (700) liegt.
pub fn find_font<'a>(fonts: &'a [FontFile], family: &str, bold: bool) -> Option<&'a FontFile> {
    let want = family.trim().to_lowercase();
    if want.is_empty() {
        return None;
    }
    let exact = |f: &&FontFile| f.names.contains(&want);
    let prefix = |f: &&FontFile| {
        f.names.iter().any(|n| {
            n.strip_prefix(&want)
                .is_some_and(|rest| rest.starts_with([' ', '-']))
        })
    };
    let target = if bold { 700u16 } else { 400 };
    let rank = |f: &&FontFile| {
        (
            f.bold != bold,
            f.special,
            f.family != want,
            f.weight.abs_diff(target),
        )
    };
    fonts
        .iter()
        .filter(exact)
        .min_by_key(rank)
        .or_else(|| fonts.iter().filter(prefix).min_by_key(rank))
}

/// Bildgröße der ersten Videospur einer MP4/MOV-Datei (Breite, Höhe), so wie der Decoder
/// sie liefert. `None`, wenn die Datei sich nicht lesen lässt.
pub fn mp4_size(bytes: &[u8]) -> Option<(u32, u32)> {
    fn boxes(d: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> {
        let mut off = 0usize;
        std::iter::from_fn(move || {
            if off + 8 > d.len() {
                return None;
            }
            let size = u32::from_be_bytes(d[off..off + 4].try_into().ok()?) as usize;
            let typ: &[u8; 4] = d[off + 4..off + 8].try_into().ok()?;
            let (hdr, size) = match size {
                1 => {
                    let s = u64::from_be_bytes(d.get(off + 8..off + 16)?.try_into().ok()?);
                    (16, usize::try_from(s).ok()?)
                }
                0 => (8, d.len() - off),
                s => (8, s),
            };
            if size < hdr || off + size > d.len() {
                return None;
            }
            let body = &d[off + hdr..off + size];
            off += size;
            Some((typ, body))
        })
    }
    fn find<'a>(d: &'a [u8], path: &[&[u8; 4]]) -> Vec<&'a [u8]> {
        let Some((first, rest)) = path.split_first() else {
            return vec![d];
        };
        boxes(d)
            .filter(|(t, _)| t == first)
            .flat_map(|(_, b)| find(b, rest))
            .collect()
    }
    for stsd in find(
        bytes,
        &[b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd"],
    ) {
        // stsd: Version/Flags (4), Anzahl (4), dann Einträge (Größe 4, Format 4, …).
        let entry = stsd.get(8..)?;
        let format = entry.get(4..8)?;
        if !matches!(
            format,
            b"avc1" | b"avc3" | b"hvc1" | b"hev1" | b"mp4v" | b"av01"
        ) {
            continue;
        }
        // Visueller Eintrag: 8 Kopf, 6 reserviert, 2 Index, 16 vordefiniert, dann Breite/Höhe.
        let w = u16::from_be_bytes(entry.get(32..34)?.try_into().ok()?) as u32;
        let h = u16::from_be_bytes(entry.get(34..36)?.try_into().ok()?) as u32;
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    None
}

/// Drehung (im Uhrzeigersinn), damit ein Video der Größe `video` die Fläche `target` (Breite,
/// Höhe in Pixeln) in derselben Ausrichtung füllt. Die TURZX-App speichert Videos für quer
/// gezeigte Themes hochkant, im Uhrzeigersinn gedreht; zurück geht es mit 270°.
/// Nachgemessen am ersten Bild von „APEX“ gegen das Standbild im Theme.
pub fn video_rotation(video: (u32, u32), target: (f32, f32)) -> u16 {
    let portrait = |w: f32, h: f32| h > w * 1.2;
    let landscape = |w: f32, h: f32| w > h * 1.2;
    let (vw, vh) = (video.0 as f32, video.1 as f32);
    if (portrait(vw, vh) && landscape(target.0, target.1))
        || (landscape(vw, vh) && portrait(target.0, target.1))
    {
        270
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(typ: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(typ);
        v.extend_from_slice(body);
        v
    }

    fn mp4(format: &[u8; 4], w: u16, h: u16) -> Vec<u8> {
        let mut entry = vec![0u8; 8 + 6 + 2 + 16];
        entry.extend_from_slice(&w.to_be_bytes());
        entry.extend_from_slice(&h.to_be_bytes());
        entry.extend_from_slice(&[0; 50]);
        let entry = mk(format, &entry[8..]);
        let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsd.extend_from_slice(&entry);
        let stbl = mk(b"stbl", &mk(b"stsd", &stsd));
        let moov = mk(b"moov", &mk(b"trak", &mk(b"mdia", &mk(b"minf", &stbl))));
        let mut file = mk(b"ftyp", b"isom");
        file.extend_from_slice(&moov);
        file
    }

    #[test]
    fn reads_video_size_from_mp4_header() {
        assert_eq!(mp4_size(&mp4(b"avc1", 480, 1920)), Some((480, 1920)));
        assert_eq!(mp4_size(&mp4(b"mp4a", 480, 1920)), None);
        assert_eq!(mp4_size(b"kein Video"), None);
        // Abgeschnitten: kein Absturz, kein Ergebnis.
        let f = mp4(b"avc1", 1920, 480);
        assert_eq!(mp4_size(&f[..f.len() - 40]), None);
    }

    #[test]
    fn upright_video_on_wide_area_turns_back() {
        assert_eq!(video_rotation((480, 1920), (1920.0, 480.0)), 270);
        assert_eq!(video_rotation((1920, 480), (480.0, 1920.0)), 270);
        assert_eq!(video_rotation((1920, 480), (1920.0, 480.0)), 0);
        assert_eq!(video_rotation((500, 500), (1920.0, 480.0)), 0);
    }

    #[test]
    fn app_dir_only_below_theme_folder() {
        let p = Path::new(r"C:\App\theme\4801920\X.turtheme");
        assert_eq!(app_dir(p), Some(PathBuf::from(r"C:\App")));
        assert_eq!(app_dir(Path::new(r"C:\Downloads\X.turtheme")), None);
    }

    #[test]
    fn finds_font_by_family_then_prefix() {
        let f = |p: &str, n: &[&str], bold: bool| FontFile {
            path: PathBuf::from(p),
            names: n.iter().map(|s| s.to_string()).collect(),
            bold,
            family: n[0].to_lowercase(),
            weight: if n.iter().any(|x| x.contains("black")) {
                900
            } else if bold {
                700
            } else {
                400
            },
            special: false,
        };
        let fonts = vec![
            f("GeForce-Bold.ttf", &["geforce", "geforce bold"], true),
            f("Kumbh-Black.ttf", &["kumbh sans black", "kumbh sans"], true),
            f(
                "Kumbh-Regular.ttf",
                &["kumbh sans", "kumbh sans regular"],
                false,
            ),
        ];
        let p = |fam: &str, bold: bool| find_font(&fonts, fam, bold).map(|f| f.path.clone());
        assert_eq!(p("GeForce", false), Some("GeForce-Bold.ttf".into()));
        assert_eq!(p("Kumbh Sans Black", false), Some("Kumbh-Black.ttf".into()));
        assert_eq!(p("Kumbh Sans", false), Some("Kumbh-Regular.ttf".into()));
        assert_eq!(p("Kumbh", true), Some("Kumbh-Black.ttf".into()));
        assert_eq!(p("Arial", false), None);
        assert_eq!(p("", false), None);
    }
}
