// SPDX-License-Identifier: GPL-3.0-or-later
//! Test images for the test assistant.

use de_devices::catalog::{Rect, Size};
use image::{Rgba, RgbaImage};

const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

/// 3×5 digits, bit 2 = left column.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// Draws a number; `vertical` writes the digits stacked (for narrow columns).
fn draw_number(
    img: &mut RgbaImage,
    n: u32,
    x: u32,
    y: u32,
    scale: u32,
    vertical: bool,
    c: Rgba<u8>,
) {
    for (i, ch) in n.to_string().bytes().enumerate() {
        let d = DIGITS[(ch - b'0') as usize];
        let (ox, oy) = if vertical {
            (x, y + i as u32 * 6 * scale)
        } else {
            (x + i as u32 * 4 * scale, y)
        };
        for (row, bits) in d.iter().enumerate() {
            for col in 0..3 {
                if bits & (4 >> col) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let (px, py) = (ox + col * scale + dx, oy + row as u32 * scale + dy);
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, c);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Colors of the border bands in the ruler image, from outside inward, each [`RULER_BAND`] pixels
/// wide: Pink, Yellow, Cyan, Green.
pub const RULER_COLORS: [[u8; 3]; 4] = [[255, 0, 255], [255, 220, 0], [0, 210, 230], [60, 220, 80]];
/// Width of a border band in pixels.
pub const RULER_BAND: u32 = 10;

fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, c: [u8; 3]) {
    for yy in y..(y + h).min(img.height()) {
        for xx in x..(x + w).min(img.width()) {
            img.put_pixel(xx, yy, Rgba([c[0], c[1], c[2], 255]));
        }
    }
}

/// Border image for checking the visible area from the catalog.
///
/// At the edge of the visible area `vis` there are four colored bands of 10 pixels each: pink on
/// the very outside, then yellow, cyan, green. Outside `vis` the image is white.
/// - Pink on the very outside on all sides: The catalog is correct.
/// - Pink missing on one side: More is cropped off there; the color that lies on the very
///   outside instead says roughly how much (yellow 10, cyan 20, green 30 pixels).
/// - White visible: The display shows more than the catalog assumes.
///
/// In the middle there is a legend: color field and number.
pub fn ruler(size: Size, vis: Rect) -> RgbaImage {
    let (w, h) = (size.width, size.height);
    let mut img = RgbaImage::from_pixel(w, h, WHITE);
    let depth = RULER_BAND * RULER_COLORS.len() as u32;
    let (x0, y0) = (vis.x.min(w), vis.y.min(h));
    let (x1, y1) = ((vis.x + vis.width).min(w), (vis.y + vis.height).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let d = (x - x0).min(y - y0).min(x1 - 1 - x).min(y1 - 1 - y);
            let c = if d < depth {
                RULER_COLORS[(d / RULER_BAND) as usize]
            } else {
                [24, 24, 32]
            };
            img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
        }
    }
    let (w, h) = (x1 - x0, y1 - y0);
    // Legend in the middle, along the longer side.
    let short = w.min(h);
    let s = (short / 6).max(8);
    let sc = (s / 9).max(1);
    let item = s + 2 * sc + 2 * 4 * sc;
    let gap = s / 2;
    let n = RULER_COLORS.len() as u32;
    let total = n * item + (n - 1) * gap;
    for (i, c) in RULER_COLORS.iter().enumerate() {
        let off = i as u32 * (item + gap);
        let (x, y) = if w >= h {
            (x0 + w.saturating_sub(total) / 2 + off, y0 + (h - s) / 2)
        } else {
            (
                x0 + (w - item) / 2,
                y0 + h.saturating_sub(n * s + (n - 1) * gap) / 2 + i as u32 * (s + gap),
            )
        };
        fill(&mut img, x, y, s, s, *c);
        let ny = y + (s - 5 * sc) / 2;
        draw_number(
            &mut img,
            i as u32 * RULER_BAND,
            x + s + 2 * sc,
            ny,
            sc,
            false,
            WHITE,
        );
    }
    img
}

/// Test images for color calibration, in **design** coordinates; content only in the visible area
/// `vis`.
///
/// - `0` Gamma: fine black-white lines, with a gray field (186) in the middle. With the correct
///   gamma (2.2) the field looks just as bright as the lines from a little distance.
/// - `1` Gamma per color: the same in three rows with only red, green and blue.
/// - `2` Grayscale: eight neutral gray tones from dark to white, for detecting color casts.
/// - `3` Colors and steps: strong and pale primary colors, with the darkest and the
///   lightest steps below (0–42 and 213–255 in steps of six).
pub fn calibration(design: Size, vis: Rect, kind: u32) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(design.width, design.height, BLACK);
    let (x0, y0, vw, vh) = (vis.x, vis.y, vis.width, vis.height);
    // Line field with color `c` (only channels with 1), middle field with 186.
    let lines = |img: &mut RgbaImage, y: u32, hh: u32, c: [u8; 3]| {
        for yy in y..y + hh {
            let on = yy % 2 == 0;
            for xx in x0..x0 + vw {
                let v = |k: u8| if on { k * 255 } else { 0 };
                img.put_pixel(xx, yy, Rgba([v(c[0]), v(c[1]), v(c[2]), 255]));
            }
        }
        let (pw, ph) = (vw / 3, hh / 2);
        let g = |k: u8| k * 186;
        fill(
            img,
            x0 + (vw - pw) / 2,
            y + (hh - ph) / 2,
            pw,
            ph,
            [g(c[0]), g(c[1]), g(c[2])],
        );
    };
    match kind {
        4 => {
            // Color chart: white, gray, red next to orange, yellow, green, blue, skin tone; below
            // grayscale, on which a color cast is easy to see.
            let top: [[u8; 3]; 8] = [
                [255, 255, 255],
                [128, 128, 128],
                [255, 0, 0],
                [255, 128, 0],
                [255, 255, 0],
                [0, 200, 0],
                [0, 64, 255],
                [224, 172, 140],
            ];
            let th = vh * 2 / 3;
            for (i, c) in top.iter().enumerate() {
                let i = i as u32;
                let (a, b) = (x0 + i * vw / 8, x0 + (i + 1) * vw / 8);
                fill(&mut img, a, y0, b - a, th, *c);
            }
            let n = 12u32;
            for i in 0..n {
                let v = (i * 255 / (n - 1)) as u8;
                let (a, b) = (x0 + i * vw / n, x0 + (i + 1) * vw / n);
                fill(&mut img, a, y0 + th, b - a, vh - th, [v, v, v]);
            }
        }
        0 => lines(&mut img, y0, vh, [1, 1, 1]),
        1 => {
            let rh = vh / 3;
            for (i, c) in [[1, 0, 0], [0, 1, 0], [0, 0, 1]].into_iter().enumerate() {
                let hh = if i == 2 { vh - 2 * rh } else { rh };
                lines(&mut img, y0 + i as u32 * rh, hh, c);
            }
        }
        2 => {
            let n = 8u32;
            for i in 0..n {
                let v = (48 + i * 207 / (n - 1)) as u8;
                let (a, b) = (x0 + i * vw / n, x0 + (i + 1) * vw / n);
                fill(&mut img, a, y0, b - a, vh, [v, v, v]);
            }
        }
        _ => {
            let full: [[u8; 3]; 6] = [
                [255, 0, 0],
                [0, 255, 0],
                [0, 0, 255],
                [0, 255, 255],
                [255, 0, 255],
                [255, 255, 0],
            ];
            let rows = [vh * 2 / 5, vh / 5, vh / 5, vh - vh * 2 / 5 - 2 * (vh / 5)];
            let mut y = y0;
            for (r, rh) in rows.into_iter().enumerate() {
                let n = if r < 2 { 6 } else { 8 };
                for i in 0..n {
                    let c = match r {
                        0 => full[i as usize],
                        1 => full[i as usize].map(|k| ((k as u32 + 255) / 2) as u8),
                        2 => [(i * 6) as u8; 3],
                        _ => [(213 + i * 6) as u8; 3],
                    };
                    let (a, b) = (x0 + i * vw / n, x0 + (i + 1) * vw / n);
                    fill(&mut img, a, y, b - a, rh, c);
                }
                y += rh;
            }
        }
    }
    img
}

/// Color and orientation image in **design** coordinates: corners red/green/blue/yellow in the
/// visible area, color gradients, arrow pointing up.
pub fn colors(design: Size, vis: Rect) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(design.width, design.height, BLACK);
    let (x0, y0, x1, y1) = (vis.x, vis.y, vis.x + vis.width, vis.y + vis.height);
    // Gradients: red, green, blue, gray in four bands.
    let bands = 4;
    for y in y0..y1 {
        let band = ((y - y0) * bands / vis.height).min(bands - 1);
        for x in x0..x1 {
            let v = ((x - x0) * 255 / vis.width.max(1)) as u8;
            let p = match band {
                0 => [v, 0, 0, 255],
                1 => [0, v, 0, 255],
                2 => [0, 0, v, 255],
                _ => [v, v, v, 255],
            };
            img.put_pixel(x, y, Rgba(p));
        }
    }
    let s = (vis.width.min(vis.height) / 8).max(4);
    let corners = [
        (x0, y0, [255, 40, 40, 255]),
        (x1 - s, y0, [40, 220, 60, 255]),
        (x0, y1 - s, [40, 110, 255, 255]),
        (x1 - s, y1 - s, [255, 210, 0, 255]),
    ];
    for (cx, cy, c) in corners {
        for y in cy..cy + s {
            for x in cx..cx + s {
                img.put_pixel(x, y, Rgba(c));
            }
        }
    }
    // Arrow pointing up in the middle.
    let (mx, my) = (x0 + vis.width / 2, y0 + vis.height / 2);
    let a = s;
    for i in 0..a {
        for x in mx.saturating_sub(i)..=mx + i {
            img.put_pixel(x, my - a / 2 + i, WHITE);
        }
    }
    for y in my + a / 2..(my + a + a / 2).min(y1) {
        for x in mx - a / 4..=mx + a / 4 {
            img.put_pixel(x, y, WHITE);
        }
    }
    // 1-px frame at the edge of the visible area.
    for x in x0..x1 {
        img.put_pixel(x, y0, WHITE);
        img.put_pixel(x, y1 - 1, WHITE);
    }
    for y in y0..y1 {
        img.put_pixel(x0, y, WHITE);
        img.put_pixel(x1 - 1, y, WHITE);
    }
    img
}
