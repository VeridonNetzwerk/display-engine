// SPDX-License-Identifier: GPL-3.0-or-later
//! Common interface for all displays (real and virtual).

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

/// Encodes an animation image for a display. Runs in its own thread, so that the next image is
/// encoded while the previous one is still being transferred over USB.
pub type FrameEncoder =
    std::sync::Arc<dyn Fn(&RgbaImage) -> Result<Vec<u8>, DisplayError> + Send + Sync>;

/// A display accepts finished images in image-memory size. Drivers know neither themes nor sensors.
pub trait Display {
    fn model(&self) -> &Model;
    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError>;
    /// An image of an animation: fast instead of lossless. Default: like [`Display::show`].
    fn show_frame(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        self.show(frame)
    }
    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError>;
    /// Encoder for animation images (`None`: the display encodes itself in `show_frame`).
    fn frame_encoder(&self) -> Option<FrameEncoder> {
        None
    }
    /// Send an animation image encoded with [`Display::frame_encoder`].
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
