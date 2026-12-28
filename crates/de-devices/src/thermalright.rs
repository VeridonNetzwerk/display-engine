// SPDX-License-Identifier: GPL-3.0-or-later
//! Thermalright displays with their own USB bulk protocol (`87AD:70DB`, e.g. GrandVision 360).
//!
//! Process from thermalright-trcc-linux (GPL-3.0, `src/trcc/adapters/device/bulk_lcd.py` and
//! `doc/PROTOCOL_USBLCDNEW.md`). **With Display Engine this has never run on a single device.**
//!
//! Only the device query (64 bytes) and whole JPEG images are sent. Brightness is unknown to this
//! protocol. If the device reports a size other than 480×480, nothing more is sent afterwards.

use crate::catalog::Model;
use crate::display::{Display, DisplayError, check_size};
use crate::transport::Transport;
use image::RgbaImage;
use std::time::Duration;

const MAGIC: [u8; 4] = [0x12, 0x34, 0x56, 0x78];
const CHUNK: usize = 16 * 1024;

/// Device query: identifier, otherwise zeros, at position 56 of command 1.
pub fn handshake() -> [u8; 64] {
    let mut b = [0u8; 64];
    b[..4].copy_from_slice(&MAGIC);
    b[56] = 1;
    b
}

/// Identifiers (PM, SUB) for which the reference knows a size other than 480×480.
pub fn other_size(pm: u8, sub: u8) -> Option<(u32, u32)> {
    Some(match (pm, sub) {
        (1, 48) => (1600, 720),
        (1, 49) => (1920, 462),
        (5 | 50, _) => (320, 240),
        (7 | 14, _) => (640, 480),
        (9 | 11 | 20, _) => (854, 480),
        (10 | 16, _) => (960, 540),
        (12, _) => (800, 480),
        (13 | 17 | 18, _) => (960, 320),
        (15, _) => (640, 172),
        (32, _) => (320, 320),
        (63 | 64, _) => (1600, 720),
        (65 | 66, _) => (1920, 462),
        (68, _) => (1280, 480),
        (69, _) => (1920, 440),
        _ => return None,
    })
}

/// 64-byte header before a JPEG image.
pub fn frame_header(w: u32, h: u32, jpeg_len: u32) -> [u8; 64] {
    let mut b = [0u8; 64];
    b[..4].copy_from_slice(&MAGIC);
    b[4..8].copy_from_slice(&2u32.to_le_bytes()); // 2 = JPEG
    b[8..12].copy_from_slice(&w.to_le_bytes());
    b[12..16].copy_from_slice(&h.to_le_bytes());
    b[56..60].copy_from_slice(&2u32.to_le_bytes());
    b[60..64].copy_from_slice(&jpeg_len.to_le_bytes());
    b
}

pub struct ThermalrightBulk<T: Transport> {
    t: T,
    model: Model,
    pm: u8,
}

impl<T: Transport> ThermalrightBulk<T> {
    pub fn connect(mut t: T, model: Model) -> Result<Self, DisplayError> {
        let tr = |e: crate::transport::TransportError| DisplayError::Transport(e.to_string());
        t.send(&handshake()).map_err(tr)?;
        let r = t.receive(Duration::from_secs(1)).map_err(tr)?;
        if r.len() < 41 || r[24] == 0 {
            return Err(DisplayError::Protocol(
                "Das Display hat nicht wie ein Thermalright-Display geantwortet.".into(),
            ));
        }
        let (pm, sub) = (r[24], r[36]);
        if let Some((w, h)) = other_size(pm, sub) {
            return Err(DisplayError::Protocol(format!(
                "Das Display meldet {w}×{h} Pixel (Kennung {pm}/{sub}). Unterstützt ist bisher nur 480×480."
            )));
        }
        Ok(Self { t, model, pm })
    }

    /// Product identifier (PM) from the response.
    pub fn firmware(&self) -> String {
        format!("PM {}", self.pm)
    }

    pub fn transport(&self) -> &T {
        &self.t
    }
}

impl<T: Transport> Display for ThermalrightBulk<T> {
    fn model(&self) -> &Model {
        &self.model
    }

    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        check_size(&self.model, frame)?;
        let rgb = image::DynamicImage::ImageRgba8(frame.clone()).to_rgb8();
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 90)
            .encode(
                rgb.as_raw(),
                frame.width() as u16,
                frame.height() as u16,
                jpeg_encoder::ColorType::Rgb,
            )
            .map_err(|e| DisplayError::Encode(e.to_string()))?;
        let mut data = frame_header(frame.width(), frame.height(), jpeg.len() as u32).to_vec();
        data.extend_from_slice(&jpeg);
        let tr = |e: crate::transport::TransportError| DisplayError::Transport(e.to_string());
        for c in data.chunks(CHUNK) {
            self.t.send(c).map_err(tr)?;
        }
        if data.len().is_multiple_of(512) {
            self.t.send(&[]).map_err(tr)?;
        }
        std::thread::sleep(Duration::from_millis(15));
        Ok(())
    }

    /// The protocol has no brightness command: has no effect.
    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError> {
        if percent > 100 {
            return Err(DisplayError::Brightness(percent));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::transport::TransportError;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Rec {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }

    impl Transport for Rec {
        fn send(&mut self, data: &[u8]) -> Result<(), TransportError> {
            self.sent.push(data.to_vec());
            Ok(())
        }
        fn receive(&mut self, t: Duration) -> Result<Vec<u8>, TransportError> {
            self.replies.pop_front().ok_or(TransportError::Timeout(t))
        }
        fn drain(&mut self) {}
    }

    fn reply(pm: u8, sub: u8) -> Vec<u8> {
        let mut r = vec![0u8; 1024];
        r[24] = pm;
        r[36] = sub;
        r
    }

    fn model() -> Model {
        Catalog::builtin()
            .find("thermalright-grandvision-480")
            .unwrap()
            .clone()
    }

    #[test]
    fn handshake_and_header_match_the_reference() {
        let h = handshake();
        assert_eq!(&h[..4], &[0x12, 0x34, 0x56, 0x78]);
        assert_eq!(h[56], 1);
        assert_eq!(h.iter().filter(|b| **b != 0).count(), 5);
        let f = frame_header(480, 480, 0x1234);
        assert_eq!(&f[4..16], &[2, 0, 0, 0, 0xE0, 1, 0, 0, 0xE0, 1, 0, 0]);
        assert_eq!(&f[56..64], &[2, 0, 0, 0, 0x34, 0x12, 0, 0]);
    }

    #[test]
    fn sends_jpeg_after_valid_reply() {
        let t = Rec {
            replies: vec![reply(3, 0)].into(),
            ..Default::default()
        };
        let m = model();
        let mut d = ThermalrightBulk::connect(t, m.clone()).unwrap();
        d.set_brightness(50).unwrap();
        d.show(&RgbaImage::from_pixel(
            480,
            480,
            image::Rgba([10, 20, 30, 255]),
        ))
        .unwrap();
        let s = &d.transport().sent;
        assert_eq!(s[0], handshake());
        assert_eq!(&s[1][..4], &MAGIC);
        // JPEG starts directly after the header.
        assert_eq!(&s[1][64..66], &[0xFF, 0xD8]);
        let len = u32::from_le_bytes(s[1][60..64].try_into().unwrap()) as usize;
        let total: usize = s[1..].iter().map(Vec::len).sum();
        assert_eq!(total, len + 64);
        assert!(s[1..].iter().all(|c| c.len() <= CHUNK));
    }

    #[test]
    fn refuses_other_sizes_and_silence() {
        let t = Rec {
            replies: vec![reply(9, 0)].into(),
            ..Default::default()
        };
        let e = ThermalrightBulk::connect(t, model()).err().unwrap();
        assert!(e.to_string().contains("854×480"));
        let t = Rec {
            replies: vec![reply(0, 0)].into(),
            ..Default::default()
        };
        assert!(ThermalrightBulk::connect(t, model()).is_err());
    }
}
