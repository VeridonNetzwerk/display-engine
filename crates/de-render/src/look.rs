// SPDX-License-Identifier: GPL-3.0-or-later
//! Appearance of an entry: mirroring and image filter.
//!
//! The source is mirrored (before fitting), the finished image is filtered (before the foreground,
//! so that a frame PNG keeps its colors).

use image::RgbaImage;
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFilter {
    #[default]
    None,
    Gray,
    Sepia,
    Invert,
    Warm,
    Cool,
    Vivid,
    Faded,
}

impl ImageFilter {
    pub const ALL: [ImageFilter; 8] = [
        ImageFilter::None,
        ImageFilter::Gray,
        ImageFilter::Sepia,
        ImageFilter::Invert,
        ImageFilter::Warm,
        ImageFilter::Cool,
        ImageFilter::Vivid,
        ImageFilter::Faded,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub mirror_h: bool,
    pub mirror_v: bool,
    pub filter: ImageFilter,
}

impl Look {
    /// Mirrored source; without mirroring the source itself.
    pub fn source<'a>(&self, src: &'a RgbaImage) -> Cow<'a, RgbaImage> {
        match (self.mirror_h, self.mirror_v) {
            (false, false) => Cow::Borrowed(src),
            (true, false) => Cow::Owned(image::imageops::flip_horizontal(src)),
            (false, true) => Cow::Owned(image::imageops::flip_vertical(src)),
            (true, true) => Cow::Owned(image::imageops::rotate180(src)),
        }
    }

    /// Applies the filter to a finished image. Transparency remains unchanged.
    pub fn filter_in_place(&self, img: &mut RgbaImage) {
        if self.filter == ImageFilter::None {
            return;
        }
        let f = self.filter;
        for p in img.pixels_mut() {
            let [r, g, b, a] = p.0;
            let (r, g, b) = apply(f, r as f32, g as f32, b as f32);
            p.0 = [clamp(r), clamp(g), clamp(b), a];
        }
    }
}

fn clamp(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

fn saturate(r: f32, g: f32, b: f32, s: f32) -> (f32, f32, f32) {
    let l = luma(r, g, b);
    (l + (r - l) * s, l + (g - l) * s, l + (b - l) * s)
}

fn apply(f: ImageFilter, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    match f {
        ImageFilter::None => (r, g, b),
        ImageFilter::Gray => {
            let l = luma(r, g, b);
            (l, l, l)
        }
        ImageFilter::Sepia => (
            0.393 * r + 0.769 * g + 0.189 * b,
            0.349 * r + 0.686 * g + 0.168 * b,
            0.272 * r + 0.534 * g + 0.131 * b,
        ),
        ImageFilter::Invert => (255.0 - r, 255.0 - g, 255.0 - b),
        ImageFilter::Warm => (r * 1.08 + 8.0, g * 1.02, b * 0.88),
        ImageFilter::Cool => (r * 0.88, g * 1.02, b * 1.08 + 8.0),
        ImageFilter::Vivid => {
            let (r, g, b) = saturate(r, g, b, 1.45);
            let c = |v: f32| (v - 128.0) * 1.1 + 128.0;
            (c(r), c(g), c(b))
        }
        ImageFilter::Faded => {
            let (r, g, b) = saturate(r, g, b, 0.6);
            let c = |v: f32| v * 0.8 + 30.0;
            (c(r), c(g), c(b))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn img() -> RgbaImage {
        let mut i = RgbaImage::new(2, 1);
        i.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        i.put_pixel(1, 0, Rgba([0, 0, 255, 128]));
        i
    }

    #[test]
    fn mirror_horizontal_swaps_columns() {
        let l = Look {
            mirror_h: true,
            ..Look::default()
        };
        let src = img();
        let out = l.source(&src);
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 255, 128]);
        assert_eq!(out.get_pixel(1, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn no_look_borrows() {
        let i = img();
        assert!(matches!(Look::default().source(&i), Cow::Borrowed(_)));
    }

    #[test]
    fn gray_and_invert_keep_alpha() {
        let mut i = img();
        Look {
            filter: ImageFilter::Gray,
            ..Look::default()
        }
        .filter_in_place(&mut i);
        let p = i.get_pixel(0, 0).0;
        assert_eq!((p[0], p[1], p[2]), (76, 76, 76));
        let mut j = img();
        Look {
            filter: ImageFilter::Invert,
            ..Look::default()
        }
        .filter_in_place(&mut j);
        assert_eq!(j.get_pixel(1, 0).0, [255, 255, 0, 128]);
    }

    #[test]
    fn every_filter_has_an_index() {
        for (i, f) in ImageFilter::ALL.iter().enumerate() {
            assert_eq!(f.index(), i);
            assert_eq!(ImageFilter::from_index(i), *f);
        }
        assert_eq!(ImageFilter::from_index(99), ImageFilter::None);
    }
}

/// Color correction for a display: per-channel gain (1.0 = unchanged), saturation (1.0 = unchanged,
/// 0 = gray), gamma (1.0 = unchanged, larger = brighter in the midtones) and additionally gamma per
/// channel (multiplied with `gamma`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorFix {
    pub gain: [f32; 3],
    pub saturation: f32,
    pub gamma: f32,
    pub channel_gamma: [f32; 3],
    /// Red hue (−0.3 … 0.3, 0 = unchanged): positive mixes blue into areas in which red
    /// predominates, negative mixes green. Neutral colors (white, gray) remain unaffected.
    pub red_hue: f32,
}

impl Default for ColorFix {
    fn default() -> Self {
        Self {
            gain: [1.0; 3],
            saturation: 1.0,
            gamma: 1.0,
            channel_gamma: [1.0; 3],
            red_hue: 0.0,
        }
    }
}

impl ColorFix {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// Applies the correction to an image.
    pub fn apply(&self, img: &mut RgbaImage) {
        if self.is_identity() {
            return;
        }
        // Gamma and gain as a table per channel.
        let mut lut = [[0u8; 256]; 3];
        for (c, table) in lut.iter_mut().enumerate() {
            for (i, v) in table.iter_mut().enumerate() {
                let g = (self.gamma * self.channel_gamma[c]).max(0.05);
                let x = (i as f32 / 255.0).powf(1.0 / g) * self.gain[c];
                *v = (x * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        // Integers instead of floating point: this runs for every image sent to the display.
        let s = (self.saturation.max(0.0) * 256.0).round() as i32;
        let hue = (self.red_hue * 256.0).round() as i32;
        let plain = lut
            .iter()
            .all(|t| t.iter().enumerate().all(|(i, v)| *v == i as u8));
        let px = img.as_chunks_mut::<4>().0;
        if !plain {
            for p in px.iter_mut() {
                for c in 0..3 {
                    p[c] = lut[c][p[c] as usize];
                }
            }
        }
        if s == 256 && hue == 0 {
            return;
        }
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: just verified that the CPU supports AVX2.
            unsafe { recolor_avx2(px, s, hue) };
            return;
        }
        recolor(px, s, hue);
    }
}

/// Saturation (`s`) and red hue (`hue`), both in 1/256.
#[inline(always)]
fn recolor(px: &mut [[u8; 4]], s: i32, hue: i32) {
    for p in px {
        let (mut r, mut g, mut b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
        // Only the amount by which red exceeds the other channels.
        let excess = (r - g.max(b)).max(0);
        b += (hue.max(0) * excess + 128) >> 8;
        g += ((-hue).max(0) * excess + 128) >> 8;
        let y = 77 * r + 150 * g + 29 * b;
        let mix = |v: i32| (y * 256 + (v * 256 - y) * s + 32768) >> 16;
        (r, g, b) = (mix(r), mix(g), mix(b));
        p[0] = r.clamp(0, 255) as u8;
        p[1] = g.clamp(0, 255) as u8;
        p[2] = b.clamp(0, 255) as u8;
    }
}

/// The same computation, translated by the compiler for AVX2 (several pixels per instruction).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn recolor_avx2(px: &mut [[u8; 4]], s: i32, hue: i32) {
    recolor(px, s, hue);
}

#[cfg(test)]
mod color_tests {
    use super::*;

    #[test]
    fn red_hue_touches_only_reds() {
        let fix = ColorFix {
            red_hue: 0.2,
            ..Default::default()
        };
        let mut img = RgbaImage::from_pixel(2, 1, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([200, 200, 200, 255]));
        fix.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 51, 255]);
        assert_eq!(
            img.get_pixel(1, 0).0,
            [200, 200, 200, 255],
            "Grau bleibt grau"
        );
    }

    #[test]
    fn identity_keeps_and_gain_changes_channels() {
        let mut img = RgbaImage::from_pixel(2, 1, image::Rgba([200, 100, 50, 255]));
        let id = ColorFix::default();
        id.apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0, [200, 100, 50, 255]);
        ColorFix {
            gain: [1.0, 1.0, 0.5],
            ..id
        }
        .apply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0, [200, 100, 25, 255]);
        ColorFix {
            saturation: 0.0,
            ..id
        }
        .apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert!(p[0] == p[1] && p[1] == p[2], "grau: {p:?}");
    }

    #[test]
    fn channel_gamma_changes_only_its_channel_mids() {
        let mut img = RgbaImage::from_pixel(1, 1, image::Rgba([128, 128, 128, 255]));
        ColorFix {
            channel_gamma: [1.0, 1.2, 1.0],
            ..ColorFix::default()
        }
        .apply(&mut img);
        let p = img.get_pixel(0, 0).0;
        assert_eq!((p[0], p[2]), (128, 128));
        assert!(p[1] > 128, "Grün heller: {p:?}");
        // Black and white remain.
        let mut bw = RgbaImage::from_pixel(1, 1, image::Rgba([255, 255, 255, 255]));
        ColorFix {
            channel_gamma: [0.7, 1.3, 1.0],
            ..ColorFix::default()
        }
        .apply(&mut bw);
        assert_eq!(bw.get_pixel(0, 0).0, [255; 4]);
    }
}
