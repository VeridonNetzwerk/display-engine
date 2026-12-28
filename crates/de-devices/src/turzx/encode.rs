// SPDX-License-Identifier: GPL-3.0-or-later
//! Image encoding for TURZX displays.
//!
//! - PNG always as RGBA (color type 6): RGB is cheaper for the decoder (libre-panel, verified).
//! - JPEG width in blocks of 16; on the 9.2" 464 instead of 480 (libre-panel after turzx-linux).
//! - Payload at most 950 000 bytes (limit from TurzxOpenSource for images).

use image::RgbaImage;

pub const MAX_PAYLOAD: usize = 950_000;
/// How often the Windows encoder has failed (for the measurement log).
pub static FALLBACKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const JPEG_QUALITIES: [u8; 4] = [90, 75, 60, 45];

#[derive(Debug, thiserror::Error)]
pub enum EncodeError {
    #[error("PNG-Kodierung fehlgeschlagen: {0}")]
    Png(String),
    #[error("JPEG-Kodierung fehlgeschlagen: {0}")]
    Jpeg(String),
    #[error("Bild ist auch als JPEG zu groß für das Display ({0} Byte)")]
    TooLarge(usize),
}

pub fn png_rgba(img: &RgbaImage) -> Result<Vec<u8>, EncodeError> {
    let mut out = Vec::with_capacity(img.as_raw().len() / 4);
    {
        let mut enc = png::Encoder::new(&mut out, img.width(), img.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc
            .write_header()
            .map_err(|e| EncodeError::Png(e.to_string()))?;
        w.write_image_data(img.as_raw())
            .map_err(|e| EncodeError::Png(e.to_string()))?;
        w.finish().map_err(|e| EncodeError::Png(e.to_string()))?;
    }
    Ok(out)
}

/// Completely transparent PNG, to clear the upper layer.
pub fn transparent_png(width: u32, height: u32) -> Result<Vec<u8>, EncodeError> {
    png_rgba(&RgbaImage::new(width, height))
}

/// Width for JPEG images: from the catalog, otherwise rounded up to 16 (unverified).
pub fn jpeg_width(catalog_width: Option<u32>, framebuffer_width: u32) -> u32 {
    catalog_width.unwrap_or(framebuffer_width.div_ceil(16) * 16)
}

/// JPEG of the first `width` columns (missing columns black), 4:2:0 (packs almost twice as fast as
/// 4:4:4), quality descending, until it fits under `MAX_PAYLOAD`.
pub fn jpeg(img: &RgbaImage, width: u32) -> Result<Vec<u8>, EncodeError> {
    jpeg_max(img, width, MAX_PAYLOAD)
}

/// Like `jpeg`, with its own limit in bytes.
pub fn jpeg_max(img: &RgbaImage, width: u32, max: usize) -> Result<Vec<u8>, EncodeError> {
    #[cfg(windows)]
    for q in JPEG_QUALITIES {
        match super::wic::jpeg(img, width, q) {
            Some(out) if out.len() <= max => return Ok(out),
            Some(_) => {}
            None => break,
        }
    }
    let h = img.height();
    let mut rgb = vec![0u8; (width * h * 3) as usize];
    let (iw, cols) = (img.width() as usize, width.min(img.width()) as usize);
    for (y, out_row) in rgb.chunks_exact_mut(width as usize * 3).enumerate() {
        let src = &img.as_raw()[y * iw * 4..y * iw * 4 + cols * 4];
        for (d, p) in out_row
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0)
        {
            *d = [p[0], p[1], p[2]];
        }
    }
    let (w16, h16) = (
        u16::try_from(width).map_err(|_| EncodeError::Jpeg("zu breit".into()))?,
        u16::try_from(h).map_err(|_| EncodeError::Jpeg("zu hoch".into()))?,
    );
    let mut last = 0;
    for q in JPEG_QUALITIES {
        #[cfg(windows)]
        FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut out = Vec::new();
        let mut enc = jpeg_encoder::Encoder::new(&mut out, q);
        enc.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_2_0);
        enc.encode(&rgb, w16, h16, jpeg_encoder::ColorType::Rgb)
            .map_err(|e| EncodeError::Jpeg(e.to_string()))?;
        if out.len() <= max {
            return Ok(out);
        }
        last = out.len();
    }
    Err(EncodeError::TooLarge(last))
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn windows_encoder_pads_and_keeps_colors() {
        let img = image::RgbaImage::from_pixel(32, 16, image::Rgba([200, 30, 10, 255]));
        let jpg = super::super::wic::jpeg(&img, 48, 90).unwrap();
        let out = image::load_from_memory(&jpg).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (48, 16));
        let p = out.get_pixel(8, 8).0;
        assert!(p[0].abs_diff(200) < 6 && p[2].abs_diff(10) < 6, "{p:?}");
        assert!(out.get_pixel(44, 8).0[0] < 10);
    }
}
