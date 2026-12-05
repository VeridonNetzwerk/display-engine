// SPDX-License-Identifier: GPL-3.0-or-later
//! Gemeinsame Schnittstelle aller Displays (echt und virtuell).

use crate::catalog::Model;
use image::RgbaImage;

#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    #[error("Bild hat {got_w}×{got_h} Pixel, das Display erwartet {want_w}×{want_h}")]
    WrongSize {
        got_w: u32,
        got_h: u32,
        want_w: u32,
        want_h: u32,
    },
    #[error("Helligkeit {0} % liegt außerhalb von 0–100 %")]
    Brightness(u8),
    #[error("{0}")]
    Transport(String),
    #[error("{0}")]
    Protocol(String),
    #[error("{0}")]
    Encode(String),
}

/// Kodiert ein Animationsbild für ein Display. Läuft in einem eigenen Thread, damit das
/// nächste Bild kodiert wird, während das vorige noch über USB geht.
pub type FrameEncoder =
    std::sync::Arc<dyn Fn(&RgbaImage) -> Result<Vec<u8>, DisplayError> + Send + Sync>;

/// Ein Display nimmt fertige Bilder in Bildspeicher-Größe entgegen.
/// Treiber kennen weder Themes noch Sensoren.
pub trait Display {
    fn model(&self) -> &Model;
    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError>;
    /// Ein Bild einer Animation: schnell statt verlustfrei. Standard: wie [`Display::show`].
    fn show_frame(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        self.show(frame)
    }
    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError>;
    /// Kodierer für Animationsbilder (`None`: das Display kodiert selbst in `show_frame`).
    fn frame_encoder(&self) -> Option<FrameEncoder> {
        None
    }
    /// Ein mit [`Display::frame_encoder`] kodiertes Animationsbild senden.
    fn show_encoded(&mut self, data: &[u8]) -> Result<(), DisplayError> {
        let _ = data;
        Err(DisplayError::Encode(
            "Vorkodierte Bilder nicht unterstützt".into(),
        ))
    }
}

pub(crate) fn check_size(model: &Model, frame: &RgbaImage) -> Result<(), DisplayError> {
    let fb = model.framebuffer;
    if frame.dimensions() != (fb.width, fb.height) {
        return Err(DisplayError::WrongSize {
            got_w: frame.width(),
            got_h: frame.height(),
            want_w: fb.width,
            want_h: fb.height,
        });
    }
    Ok(())
}
