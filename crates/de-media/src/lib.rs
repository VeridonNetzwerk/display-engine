// SPDX-License-Identifier: GPL-3.0-or-later
//! Bewegte Quellen: animierte GIFs, Videos (Windows Media Foundation) und Diashows.
//!
//! Jede Quelle liefert Bild für Bild in ihrer eigenen Größe plus die Zeit bis zum nächsten
//! Bild. Einpassen und Drehen macht der Compositor; diese Crate kennt keine Displays.

use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub mod audio;
pub mod cursor;
pub mod dock;
pub mod gif;
pub mod slideshow;
pub mod video;
pub mod web;
pub mod web_helper;
pub mod window;

#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum MediaError {
    #[error("Datei nicht gefunden: {0}")]
    Missing(PathBuf),
    #[error("Datei lässt sich nicht lesen: {0}")]
    Unreadable(String),
    #[error("Datei enthält keine Bilder")]
    Empty,
    #[error("Bild ist zu groß ({0}×{1} Pixel)")]
    TooLarge(u32, u32),
}

/// Längste erlaubte Bildseite.
pub const MAX_SIDE: u32 = 16_384;
/// Kürzeste Zeit zwischen zwei Bildern (begrenzt auf höchstens 50 Bilder/s).
pub const MIN_DELAY: Duration = Duration::from_millis(20);

pub struct Frame {
    pub image: RgbaImage,
    /// Wie lange dieses Bild stehen bleibt.
    pub delay: Duration,
}

/// Eine Quelle, die endlos Bilder liefert (am Ende beginnt sie von vorn).
pub trait FrameSource: Send {
    fn next_frame(&mut self) -> Result<Frame, MediaError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Gif,
    Video,
}

pub const VIDEO_EXTENSIONS: [&str; 6] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv"];

pub fn kind_of(path: &Path) -> Option<MediaKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" => Some(MediaKind::Image),
        "gif" => Some(MediaKind::Gif),
        e if VIDEO_EXTENSIONS.contains(&e) => Some(MediaKind::Video),
        _ => None,
    }
}

/// Öffnet eine Datei als endlose Quelle (GIF oder Video).
pub fn open(path: &Path) -> Result<Box<dyn FrameSource>, MediaError> {
    match kind_of(path) {
        Some(MediaKind::Gif) => Ok(Box::new(gif::GifSource::open(path)?)),
        Some(MediaKind::Video) => Ok(Box::new(video::VideoSource::open(path)?)),
        _ => Err(MediaError::Unreadable(format!(
            "{} ist weder GIF noch Video",
            path.display()
        ))),
    }
}

/// Erstes Bild einer Datei (Bild, GIF oder Video) – für Kacheln und Vorschau.
pub fn first_frame(path: &Path) -> Result<RgbaImage, MediaError> {
    match kind_of(path) {
        Some(MediaKind::Gif) | Some(MediaKind::Video) => Ok(open(path)?.next_frame()?.image),
        _ => load_still(path),
    }
}

/// Lädt ein Standbild (PNG/JPEG) mit Größengrenze.
pub fn load_still(path: &Path) -> Result<RgbaImage, MediaError> {
    let mut reader = image::ImageReader::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => MediaError::Missing(path.to_path_buf()),
        _ => MediaError::Unreadable(e.to_string()),
    })?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let reader = reader
        .with_guessed_format()
        .map_err(|e| MediaError::Unreadable(e.to_string()))?;
    Ok(reader
        .decode()
        .map_err(|e| MediaError::Unreadable(e.to_string()))?
        .to_rgba8())
}
