// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometry between the design canvas and the image buffer.
//!
//! **Convention:** The design canvas is what the user sees and designs.
//! The image buffer (`framebuffer`) is the orientation in which the device expects images.
//! `Rotation::R90` means: the design is rotated 90° **clockwise** to produce the
//! image buffer. A design pixel `(dx, dy)` of a canvas of height `H` then lands at `(H - 1 - dy,
//! dx)` in the image buffer.
//!
//! On the 9.2" (image buffer 480×1920 portrait), "landscape" is therefore `R90`; this matches
//! libre-panel (design 1920×480 is rotated with PIL `ROTATE_270`, i.e. 90° clockwise).

use de_devices::catalog::{Rect, Size};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rotation {
    #[default]
    R0,
    R90,
    R180,
    R270,
}

impl Rotation {
    pub fn from_degrees(deg: u32) -> Option<Self> {
        match deg % 360 {
            0 => Some(Self::R0),
            90 => Some(Self::R90),
            180 => Some(Self::R180),
            270 => Some(Self::R270),
            _ => None,
        }
    }

    pub fn degrees(self) -> u32 {
        match self {
            Self::R0 => 0,
            Self::R90 => 90,
            Self::R180 => 180,
            Self::R270 => 270,
        }
    }

    fn swaps(self) -> bool {
        matches!(self, Self::R90 | Self::R270)
    }
}

/// The rotation with which content of size `content` (width, height) appears on this image buffer
/// in its own orientation: landscape stays landscape, portrait stays portrait. Thus the content
/// (e.g. the canvas of a theme) determines how the display is rotated. Without size: landscape.
pub fn rotation_for(framebuffer: Size, content: Option<(u32, u32)>) -> Rotation {
    let content_portrait = content.is_some_and(|(w, h)| h > w);
    let panel_portrait = framebuffer.height > framebuffer.width;
    if content_portrait == panel_portrait {
        Rotation::R0
    } else {
        Rotation::R90
    }
}

/// Size of the design canvas for an image buffer and a rotation.
pub fn design_size(framebuffer: Size, rot: Rotation) -> Size {
    if rot.swaps() {
        Size {
            width: framebuffer.height,
            height: framebuffer.width,
        }
    } else {
        framebuffer
    }
}

/// Visible area, converted from image-buffer to design coordinates.
pub fn visible_in_design(visible: Rect, framebuffer: Size, rot: Rotation) -> Rect {
    let d = design_size(framebuffer, rot);
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = visible;
    match rot {
        Rotation::R0 => visible,
        Rotation::R90 => Rect {
            x: y,
            y: d.height - x - w,
            width: h,
            height: w,
        },
        Rotation::R180 => Rect {
            x: d.width - x - w,
            y: d.height - y - h,
            width: w,
            height: h,
        },
        Rotation::R270 => Rect {
            x: d.width - y - h,
            y: x,
            width: h,
            height: w,
        },
    }
}

/// Image-buffer coordinate of a design pixel.
pub(crate) fn design_to_fb(dx: u32, dy: u32, design: Size, rot: Rotation) -> (u32, u32) {
    match rot {
        Rotation::R0 => (dx, dy),
        Rotation::R90 => (design.height - 1 - dy, dx),
        Rotation::R180 => (design.width - 1 - dx, design.height - 1 - dy),
        Rotation::R270 => (dy, design.width - 1 - dx),
    }
}

/// How well a source fits the visible area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitState {
    /// Same size: shown 1:1.
    Exact,
    /// Same aspect ratio (±2 %): only scaled up or down.
    Scaled,
    /// Different aspect ratio: fitting required (crop, letterbox or stretch).
    Mismatch,
}

/// Compares source size and visible area (both width × height in design orientation).
pub fn fit_state(src: (u32, u32), target: (u32, u32)) -> FitState {
    if src == target {
        return FitState::Exact;
    }
    if src.0 == 0 || src.1 == 0 || target.0 == 0 || target.1 == 0 {
        return FitState::Mismatch;
    }
    let a = src.0 as f64 / src.1 as f64;
    let b = target.0 as f64 / target.1 as f64;
    if (a / b - 1.0).abs() <= 0.02 {
        FitState::Scaled
    } else {
        FitState::Mismatch
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    #[test]
    fn same_size_is_exact() {
        assert_eq!(fit_state((1920, 462), (1920, 462)), FitState::Exact);
    }

    #[test]
    fn same_ratio_is_scaled() {
        assert_eq!(fit_state((960, 231), (1920, 462)), FitState::Scaled);
        assert_eq!(fit_state((3840, 2160), (1920, 1080)), FitState::Scaled);
    }

    #[test]
    fn other_ratio_or_turned_is_mismatch() {
        assert_eq!(fit_state((1920, 1080), (1920, 462)), FitState::Mismatch);
        assert_eq!(fit_state((462, 1920), (1920, 462)), FitState::Mismatch);
        assert_eq!(fit_state((0, 0), (1920, 462)), FitState::Mismatch);
    }
}

#[cfg(test)]
mod rotation_tests {
    use super::*;

    #[test]
    fn content_decides_orientation() {
        let tall = Size {
            width: 480,
            height: 1920,
        };
        let wide = Size {
            width: 1920,
            height: 480,
        };
        assert_eq!(rotation_for(tall, Some((1920, 480))), Rotation::R90);
        assert_eq!(rotation_for(tall, Some((480, 1920))), Rotation::R0);
        assert_eq!(rotation_for(tall, None), Rotation::R90);
        assert_eq!(rotation_for(wide, Some((1920, 480))), Rotation::R0);
        assert_eq!(rotation_for(wide, Some((480, 1920))), Rotation::R90);
        assert_eq!(rotation_for(wide, Some((500, 500))), Rotation::R0);
    }
}
