// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometrie zwischen Design-Leinwand und Bildspeicher.
//!
//! **Konvention:** Die Design-Leinwand ist das, was der Nutzer sieht und gestaltet.
//! Der Bildspeicher (`framebuffer`) ist die Ausrichtung, in der das Gerät Bilder erwartet.
//! `Rotation::R90` heißt: Das Design wird um 90° **im Uhrzeigersinn** gedreht, um den
//! Bildspeicher zu ergeben. Ein Design-Pixel `(dx, dy)` einer Leinwand der Höhe `H` landet
//! dann bei `(H - 1 - dy, dx)` im Bildspeicher.
//!
//! Beim 9,2" (Bildspeicher 480×1920 hochkant) ist „quer“ also `R90`; das deckt sich mit
//! libre-panel (Design 1920×480 wird mit PIL `ROTATE_270` gedreht, also 90° im Uhrzeigersinn).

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

/// Drehung, mit der Inhalt der Größe `content` (Breite, Höhe) auf diesem Bildspeicher in seiner
/// eigenen Ausrichtung erscheint: Quer bleibt quer, hochkant bleibt hochkant. So bestimmt der
/// Inhalt (z. B. die Leinwand eines Themes), wie das Display gedreht wird. Ohne Größe: quer.
pub fn rotation_for(framebuffer: Size, content: Option<(u32, u32)>) -> Rotation {
    let content_portrait = content.is_some_and(|(w, h)| h > w);
    let panel_portrait = framebuffer.height > framebuffer.width;
    if content_portrait == panel_portrait {
        Rotation::R0
    } else {
        Rotation::R90
    }
}

/// Größe der Design-Leinwand für einen Bildspeicher und eine Drehung.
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

/// Sichtbarer Bereich, umgerechnet von Bildspeicher- in Design-Koordinaten.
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

/// Bildspeicher-Koordinate eines Design-Pixels.
pub(crate) fn design_to_fb(dx: u32, dy: u32, design: Size, rot: Rotation) -> (u32, u32) {
    match rot {
        Rotation::R0 => (dx, dy),
        Rotation::R90 => (design.height - 1 - dy, dx),
        Rotation::R180 => (design.width - 1 - dx, design.height - 1 - dy),
        Rotation::R270 => (dy, design.width - 1 - dx),
    }
}

/// Wie gut eine Quelle auf den sichtbaren Bereich passt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitState {
    /// Gleiche Größe: wird 1:1 gezeigt.
    Exact,
    /// Gleiches Seitenverhältnis (±2 %): wird nur größer oder kleiner gerechnet.
    Scaled,
    /// Anderes Seitenverhältnis: Einpassen nötig (abschneiden, Rand oder verzerren).
    Mismatch,
}

/// Vergleicht Quellgröße und sichtbaren Bereich (beides Breite × Höhe in Design-Ausrichtung).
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
