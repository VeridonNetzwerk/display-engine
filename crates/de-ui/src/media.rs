// SPDX-License-Identifier: GPL-3.0-or-later
//! Erstes Bild eines Bibliothekseintrags laden (mit Größengrenze) und Vorschaubilder.

use de_core::library::{Item, Kind};
use de_media::MediaError;
use de_media::window::WindowMatch;
use image::{Rgba, RgbaImage};
use std::path::Path;
use std::time::Duration;

pub use de_media::MAX_SIDE;

#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    Missing,
    Unreadable(String),
}

impl From<MediaError> for LoadError {
    fn from(e: MediaError) -> Self {
        match e {
            MediaError::Missing(_) => LoadError::Missing,
            other => LoadError::Unreadable(other.to_string()),
        }
    }
}

pub fn load_image(path: &Path) -> Result<RgbaImage, LoadError> {
    Ok(de_media::load_still(path)?)
}

fn address(item: &Item) -> Result<&str, LoadError> {
    item.address
        .as_deref()
        .ok_or_else(|| LoadError::Unreadable("Adresse fehlt".into()))
}

/// Erstes Bild: Standbild, erstes GIF-/Videobild, erstes Diashow-Bild, die geladene Webseite
/// (in `size`, der sichtbaren Displaygröße) oder das Fenster.
pub fn load_first(item: &Item, size: (u32, u32)) -> Result<RgbaImage, LoadError> {
    use de_media::FrameSource;
    match item.kind {
        Kind::Image => load_image(&item.path),
        Kind::Gif | Kind::Video => Ok(de_media::first_frame(&item.path)?),
        Kind::Slideshow => {
            let mut s = de_media::slideshow::Slideshow::open(&item.path, Duration::from_secs(1))?;
            Ok(s.next_frame()?.image)
        }
        Kind::Web => {
            let mut s =
                de_media::web::WebSource::open(address(item)?, size, Duration::from_secs(1))?;
            Ok(s.next_frame()?.image)
        }
        Kind::Theme => {
            let mut s = crate::theme_src::ThemeSource::open(&item.path, &item.props)?;
            Ok(s.next_frame()?.image)
        }
        Kind::Window => {
            let mut s = de_media::window::WindowSource::new(
                WindowMatch::parse(address(item)?),
                Duration::from_secs(1),
            );
            match s.next_frame() {
                Ok(f) => Ok(f.image),
                // Ein festes Programm startet erst beim Anzeigen: bis dahin dunkel.
                Err(_) if item.pinned => Ok(RgbaImage::from_pixel(
                    size.0.max(1),
                    size.1.max(1),
                    image::Rgba([0, 0, 0, 255]),
                )),
                Err(e) => Err(e.into()),
            }
        }
    }
}

/// Standbild für Kacheln: bei Themes ohne eigene Einstellungen das eingebettete
/// `preview.png`, wenn es in voller Theme-Größe vorliegt (ältere Dateien haben nur 480 Pixel
/// Breite und werden wie bisher gerendert). Spart das Laden aller Bilder und Videos des Themes.
/// Sonst wie [`load_first`].
pub fn load_still(item: &Item, size: (u32, u32)) -> Result<RgbaImage, LoadError> {
    if item.kind == Kind::Theme && item.props.is_empty() {
        let canvas = de_theme::Package::load_theme_only(&item.path)
            .ok()
            .map(|t| (t.canvas.width, t.canvas.height));
        let img = de_theme::read_preview(&item.path)
            .and_then(|b| image::load_from_memory(&b).ok())
            .map(|i| i.to_rgba8());
        if let (Some(c), Some(img)) = (canvas, img) {
            let long = c.0.max(c.1);
            let want = if long > de_theme::package::PREVIEW_MAX {
                let s = de_theme::package::PREVIEW_MAX as f32 / long as f32;
                (
                    ((c.0 as f32 * s).round() as u32).max(1),
                    ((c.1 as f32 * s).round() as u32).max(1),
                )
            } else {
                c
            };
            if img.dimensions() == want {
                return Ok(img);
            }
        }
    }
    load_first(item, size)
}

/// Platzhalter für Kacheln von Webseiten (ein Browser je Kachel wäre zu teuer) und
/// geschlossenen Fenstern: ruhiger Verlauf in den Farben der Oberfläche.
pub fn placeholder(w: u32, h: u32) -> RgbaImage {
    let (a, b) = ([27.0f32, 29.0, 42.0], [109.0f32, 91.0, 255.0]);
    RgbaImage::from_fn(w, h, |x, y| {
        let t = ((x as f32 / w as f32) * 0.7 + (y as f32 / h as f32) * 0.3).powf(2.2) * 0.55;
        let c = |i: usize| (a[i] + (b[i] - a[i]) * t) as u8;
        Rgba([c(0), c(1), c(2), 255])
    })
}

/// Kürzeste Seite eines Vorschaubilds: Die Kacheln schneiden quadratisch aus, bei breiten
/// Themes (1920 × 480) ist also die kurze Seite zu sehen. Mit Reserve für 150 % Anzeigegröße.
pub const THUMB_SHORT: u32 = 320;
/// Obergrenze der langen Seite (Speicher).
pub const THUMB_LONG_MAX: u32 = 1280;

/// Vorschaubild und die Originalgröße. Lange Seite mindestens `max`, kurze Seite mindestens
/// [`THUMB_SHORT`] (lange Seite höchstens [`THUMB_LONG_MAX`]), nie größer als das Original.
pub fn thumbnail(item: &Item, max: u32) -> Result<(RgbaImage, (u32, u32)), LoadError> {
    let img = match item.kind {
        Kind::Web => placeholder(max, max / 4),
        Kind::Window => load_first(item, (0, 0)).unwrap_or_else(|_| placeholder(max, max / 4)),
        _ => load_still(item, (0, 0))?,
    };
    let dims = img.dimensions();
    let (w, h) = dims;
    let (tw, th) = thumb_size(w, h, max);
    if (tw, th) == (w, h) {
        return Ok((img, dims));
    }
    Ok((image::imageops::thumbnail(&img, tw, th), dims))
}

/// Zielgröße eines Vorschaubilds (siehe [`thumbnail`]).
pub fn thumb_size(w: u32, h: u32, max: u32) -> (u32, u32) {
    let (long, short) = (w.max(h).max(1) as f32, w.min(h).max(1) as f32);
    let s = (max as f32 / long)
        .max(THUMB_SHORT as f32 / short)
        .min(THUMB_LONG_MAX as f32 / long)
        .min(1.0);
    (
        ((w as f32 * s).round() as u32).max(1),
        ((h as f32 * s).round() as u32).max(1),
    )
}

#[cfg(test)]
mod thumb_tests {
    use super::thumb_size;

    #[test]
    fn wide_themes_keep_a_sharp_short_side() {
        assert_eq!(thumb_size(1920, 480, 360), (1280, 320));
        assert_eq!(thumb_size(480, 1920, 360), (320, 1280));
        assert_eq!(thumb_size(1920, 1080, 360), (569, 320));
        // nie vergrößern
        assert_eq!(thumb_size(200, 100, 360), (200, 100));
    }
}

#[cfg(test)]
mod still_tests {
    use super::*;

    fn theme_item(dir: &Path, name: &str, preview: &RgbaImage) -> Item {
        let pkg = de_theme::Package {
            theme: de_theme::edit::blank(1920, 480, "Test"),
            assets: Default::default(),
        };
        let path = dir.join(name);
        pkg.save_with_preview(&path, Some(&de_theme::preview_png(preview)))
            .unwrap();
        let mut item: Item =
            serde_json::from_value(serde_json::json!({ "id": 1, "path": path })).unwrap();
        item.kind = Kind::Theme;
        item
    }

    #[test]
    fn full_size_preview_is_used_old_small_one_is_not() {
        let dir = std::env::temp_dir().join(format!("de-still-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let red = RgbaImage::from_pixel(1920, 480, Rgba([255, 0, 0, 255]));
        let item = theme_item(&dir, "full.detheme", &red);
        let img = load_still(&item, (0, 0)).unwrap();
        assert_eq!(img.dimensions(), (1920, 480));
        assert_eq!(img.get_pixel(10, 10).0, [255, 0, 0, 255]);

        // Alte Datei mit 480 Pixel breiter Vorschau: wird wie bisher gerendert.
        let small = RgbaImage::from_pixel(480, 120, Rgba([255, 0, 0, 255]));
        let item = theme_item(&dir, "old.detheme", &small);
        let img = load_still(&item, (0, 0)).unwrap();
        assert_eq!(img.dimensions(), (1920, 480));
        assert_ne!(img.get_pixel(10, 10).0, [255, 0, 0, 255]);

        // Eigene Einstellungen im Eintrag: immer rendern.
        let mut item = theme_item(&dir, "props.detheme", &red);
        item.props.insert("x".into(), "1".into());
        assert_ne!(
            load_still(&item, (0, 0)).unwrap().get_pixel(10, 10).0,
            [255, 0, 0, 255]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
