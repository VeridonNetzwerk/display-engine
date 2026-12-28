// SPDX-License-Identifier: GPL-3.0-or-later
//! Compositor: Quelle einpassen, zoomen, verschieben, drehen.

use crate::layout::{Rotation, design_size, design_to_fb, visible_in_design};
use de_devices::catalog::{Rect, Size};
use image::{Rgba, RgbaImage};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// Füllt den sichtbaren Bereich, schneidet mittig ab, ohne zu verzerren.
    #[default]
    Fill,
    /// Zeigt das ganze Bild, Rest bleibt schwarz.
    Contain,
    /// Verzerrt auf die Größe des sichtbaren Bereichs.
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub fit: Fit,
    /// 1.0 = 100 %.
    pub zoom: f32,
    /// Versatz in Design-Pixeln.
    pub offset: (i32, i32),
    pub rotation: Rotation,
    /// Inhalt stammt aus einem TURZX-Theme (Hersteller-Leinwand): In voller Bildspeichergröße
    /// wird er in den sichtbaren Bereich gestaucht statt 1:1 gezeigt.
    pub vendor_canvas: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            fit: Fit::Fill,
            zoom: 1.0,
            offset: (0, 0),
            rotation: Rotation::R0,
            vendor_canvas: false,
        }
    }
}

/// Setzt `src` in den sichtbaren Bereich und liefert ein deckendes Bild in
/// Bildspeicher-Größe und -Ausrichtung. Alles außerhalb des sichtbaren Bereichs ist schwarz.
pub fn compose(src: &RgbaImage, framebuffer: Size, visible: Rect, p: &Placement) -> RgbaImage {
    let design = design_size(framebuffer, p.rotation);
    let vis = visible_in_design(visible, framebuffer, p.rotation);
    // Schnelle Wege nur für deckende Bilder; Lage und Deckkraft einmal bestimmen.
    if let Some(t) = transform(src, design, vis, p)
        && is_opaque(src)
    {
        let (sx, sy, tx, ty) = t;
        if sx == 1.0 && sy == 1.0 && tx.fract() == 0.0 && ty.fract() == 0.0 {
            return blit(
                src,
                design,
                vis,
                (tx as i64, ty as i64),
                framebuffer,
                p.rotation,
            );
        }
        return scale_blit(src, design, vis, t, framebuffer, p.rotation);
    }
    let canvas = draw_design(src, design, vis, p, true);
    to_framebuffer(&canvas, design, framebuffer, p.rotation)
}

fn is_opaque(src: &RgbaImage) -> bool {
    src.as_raw().as_chunks::<4>().0.iter().all(|p| p[3] == 255)
}

/// Skalierung und Verschiebung (Design-Pixel) für `src` im sichtbaren Bereich.
fn transform(
    src: &RgbaImage,
    design: Size,
    vis: Rect,
    p: &Placement,
) -> Option<(f32, f32, f32, f32)> {
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    if sw == 0.0 || sh == 0.0 {
        return None;
    }
    // Für den ganzen Bildspeicher gemacht (z. B. 1920 × 480 beim 9,2″, dessen Rand ein paar
    // Pixel verdeckt). TURZX-Themes (Hersteller-Leinwand) werden in den sichtbaren Bereich
    // gestaucht, nichts fällt weg: TurzxOpenSource nennt für das 9,2″ eine Ausgabe von 464
    // statt der 480 der Hersteller-Themes. Alles andere 1:1 an den Ursprung, der verdeckte Teil
    // fällt weg.
    // „Einpassen“ zählt hier wie „Füllen“: das Bild hat schon genau die Größe der Leinwand.
    if (src.width(), src.height()) == (design.width, design.height)
        && p.fit != Fit::Stretch
        && (p.zoom - 1.0).abs() < 1e-6
    {
        if !p.vendor_canvas {
            return Some((1.0, 1.0, p.offset.0 as f32, p.offset.1 as f32));
        }
        return Some((
            vis.width as f32 / sw,
            vis.height as f32 / sh,
            vis.x as f32 + p.offset.0 as f32,
            vis.y as f32 + p.offset.1 as f32,
        ));
    }
    let (vw, vh) = (vis.width as f32, vis.height as f32);
    let zoom = if p.zoom.is_finite() && p.zoom > 0.0 {
        p.zoom
    } else {
        1.0
    };
    let (sx, sy) = match p.fit {
        Fit::Fill => {
            let s = (vw / sw).max(vh / sh);
            (s, s)
        }
        Fit::Contain => {
            let s = (vw / sw).min(vh / sh);
            (s, s)
        }
        Fit::Stretch => (vw / sw, vh / sh),
    };
    let (sx, sy) = (sx * zoom, sy * zoom);
    let tx = vis.x as f32 + (vw - sw * sx) / 2.0 + p.offset.0 as f32;
    let ty = vis.y as f32 + (vh - sh * sy) / 2.0 + p.offset.1 as f32;
    Some((sx, sy, tx, ty))
}

/// Schneller Weg für unskalierte, deckende Quellen (typisch: Videos): Pixel direkt
/// kopieren und dabei drehen, ohne Zwischenbilder.
fn blit(
    src: &RgbaImage,
    design: Size,
    vis: Rect,
    t: (i64, i64),
    fb: Size,
    rot: Rotation,
) -> RgbaImage {
    let mut out = vec![0u8; (fb.width * fb.height * 4) as usize];
    let dst = out.as_chunks_mut::<4>().0;
    for px in dst.iter_mut() {
        px[3] = 255;
    }
    let (base, step_x, step_y) = steps(design, fb, rot);
    let pixels = src.as_raw().as_chunks::<4>().0;
    let (sw, sh) = (src.width() as i64, src.height() as i64);
    let x0 = (vis.x as i64).max(t.0);
    let x1 = ((vis.x + vis.width) as i64).min(t.0 + sw);
    // In Streifen: Beim Drehen um 90° springt jeder Schritt eine ganze Zeile weit, so bleibt
    // das Ziel trotzdem im schnellen Zwischenspeicher.
    const STRIP: i64 = 32;
    let mut left = x0;
    while left < x1 {
        let right = (left + STRIP).min(x1);
        for dy in vis.y..vis.y + vis.height {
            let syy = dy as i64 - t.1;
            if syy < 0 || syy >= sh {
                continue;
            }
            let mut o = base + dy as isize * step_y + left as isize * step_x;
            let row = (syy * sw) as usize;
            for p in &pixels[row + (left - t.0) as usize..row + (right - t.0) as usize] {
                dst[o as usize] = *p;
                o += step_x;
            }
        }
        left = right;
    }
    RgbaImage::from_raw(fb.width, fb.height, out).expect("Puffergröße passt")
}

/// Für deckende Quellen mit Skalierung: bilinear abtasten und dabei direkt drehen, in einem
/// Durchgang ohne Zwischenbilder. Gewichte je Spalte und Zeile werden einmal berechnet.
fn scale_blit(
    src: &RgbaImage,
    design: Size,
    vis: Rect,
    (sx, sy, tx, ty): (f32, f32, f32, f32),
    fb: Size,
    rot: Rotation,
) -> RgbaImage {
    let mut out = vec![0u8; (fb.width * fb.height * 4) as usize];
    let dst = out.as_chunks_mut::<4>().0;
    for px in dst.iter_mut() {
        px[3] = 255;
    }
    let (base, step_x, step_y) = steps(design, fb, rot);
    let (sw, sh) = (src.width(), src.height());
    // (Index 0, Index 1, Gewicht von Index 1 in 1/256) oder None außerhalb der Quelle.
    let taps = |from: u32,
                len: u32,
                scale: f32,
                shift: f32,
                size: u32|
     -> Vec<Option<(usize, usize, u32)>> {
        (from..from + len)
            .map(|d| {
                let u = (d as f32 + 0.5 - shift) / scale - 0.5;
                if u < -0.5 || u > size as f32 - 0.5 {
                    return None;
                }
                let u = u.clamp(0.0, (size - 1) as f32);
                let i0 = u.floor() as u32;
                let i1 = (i0 + 1).min(size - 1);
                let w = ((u - i0 as f32) * 256.0).round() as u32;
                Some((i0 as usize, i1 as usize, w))
            })
            .collect()
    };
    let cols = taps(vis.x, vis.width, sx, tx, sw);
    let rows = taps(vis.y, vis.height, sy, ty, sh);
    let pixels = src.as_raw().as_chunks::<4>().0;
    let stride = sw as usize;
    let lerp = |a: u8, b: u8, w: u32| (a as u32 * (256 - w) + b as u32 * w) >> 8;
    for (ry, row) in rows.iter().enumerate() {
        let Some((y0, y1, wy)) = *row else { continue };
        let (r0, r1) = (&pixels[y0 * stride..], &pixels[y1 * stride..]);
        let dy = vis.y as isize + ry as isize;
        let mut o = base + dy * step_y + vis.x as isize * step_x;
        for col in &cols {
            if let Some((x0, x1, wx)) = *col {
                let (a, b, c, d) = (r0[x0], r0[x1], r1[x0], r1[x1]);
                let mut px = [0u8, 0, 0, 255];
                for k in 0..3 {
                    let top = lerp(a[k], b[k], wx);
                    let bottom = lerp(c[k], d[k], wx);
                    px[k] = ((top * (256 - wy) + bottom * wy) >> 8) as u8;
                }
                dst[o as usize] = px;
            }
            o += step_x;
        }
    }
    RgbaImage::from_raw(fb.width, fb.height, out).expect("Puffergröße passt")
}

/// Index des Design-Pixels (0, 0) im Bildspeicher und die Schritte für +1 in x und y.
fn steps(design: Size, fb: Size, rot: Rotation) -> (isize, isize, isize) {
    let idx = |dx: u32, dy: u32| {
        let (fx, fy) = design_to_fb(dx, dy, design, rot);
        (fy * fb.width + fx) as isize
    };
    let base = idx(0, 0);
    let step_x = if design.width > 1 {
        idx(1, 0) - base
    } else {
        0
    };
    let step_y = if design.height > 1 {
        idx(0, 1) - base
    } else {
        0
    };
    (base, step_x, step_y)
}

/// Vordergrund-Ebene: `src` ganz gezeigt (mittig) im sichtbaren Bereich, Transparenz bleibt
/// erhalten. Ergebnis in Bildspeicher-Größe und -Ausrichtung, zum Mischen mit [`blend_over`].
pub fn compose_layer(
    src: &RgbaImage,
    framebuffer: Size,
    visible: Rect,
    rotation: Rotation,
) -> RgbaImage {
    let p = Placement {
        fit: Fit::Contain,
        rotation,
        ..Placement::default()
    };
    let design = design_size(framebuffer, rotation);
    let vis = visible_in_design(visible, framebuffer, rotation);
    let canvas = draw_design(src, design, vis, &p, false);
    let data = canvas.data();
    let mut out = RgbaImage::new(framebuffer.width, framebuffer.height);
    for dy in 0..design.height {
        for dx in 0..design.width {
            let i = ((dy * design.width + dx) * 4) as usize;
            let a = data[i + 3];
            let un = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((c as u16 * 255 + a as u16 / 2) / a as u16).min(255) as u8
                }
            };
            let (fx, fy) = design_to_fb(dx, dy, design, rotation);
            out.put_pixel(
                fx,
                fy,
                Rgba([un(data[i]), un(data[i + 1]), un(data[i + 2]), a]),
            );
        }
    }
    out
}

/// Legt `top` (gleiche Größe, mit Transparenz) über `base`. `base` bleibt deckend.
pub fn blend_over(base: &mut RgbaImage, top: &RgbaImage) {
    if base.dimensions() != top.dimensions() {
        return;
    }
    for (b, t) in base.pixels_mut().zip(top.pixels()) {
        let a = t.0[3] as u16;
        if a == 0 {
            continue;
        }
        for c in 0..3 {
            b.0[c] = ((t.0[c] as u16 * a + b.0[c] as u16 * (255 - a) + 127) / 255) as u8;
        }
        b.0[3] = 255;
    }
}

fn draw_design(src: &RgbaImage, design: Size, vis: Rect, p: &Placement, black: bool) -> Pixmap {
    let mut canvas = Pixmap::new(design.width, design.height).expect("Leinwand > 0");
    if black {
        canvas.fill(tiny_skia::Color::BLACK);
    }
    let Some((sx, sy, tx, ty)) = transform(src, design, vis, p) else {
        return canvas;
    };

    let source = to_pixmap(src);
    let mut layer = Pixmap::new(vis.width, vis.height).expect("sichtbarer Bereich > 0");
    // Unskaliert und auf ganze Pixel verschoben (typisch für Videos): Nearest ist exakt und
    // deutlich schneller.
    let exact = sx == 1.0 && sy == 1.0 && tx.fract() == 0.0 && ty.fract() == 0.0;
    let paint = PixmapPaint {
        quality: if exact {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bilinear
        },
        ..PixmapPaint::default()
    };
    layer.draw_pixmap(
        0,
        0,
        source.as_ref(),
        &paint,
        Transform::from_row(sx, 0.0, 0.0, sy, tx - vis.x as f32, ty - vis.y as f32),
        None,
    );
    canvas.draw_pixmap(
        vis.x as i32,
        vis.y as i32,
        layer.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    canvas
}

fn to_pixmap(src: &RgbaImage) -> Pixmap {
    let size = tiny_skia::IntSize::from_wh(src.width(), src.height()).expect("Bild > 0");
    // Deckende Bilder (Fotos, Videos) sind schon „vormultipliziert“.
    if is_opaque(src) {
        return Pixmap::from_vec(src.as_raw().clone(), size).expect("Puffergröße passt");
    }
    let mut data = Vec::with_capacity(src.as_raw().len());
    for px in src.pixels() {
        let [r, g, b, a] = px.0;
        let pm = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
        data.extend_from_slice(&[pm(r), pm(g), pm(b), a]);
    }
    Pixmap::from_vec(
        data,
        tiny_skia::IntSize::from_wh(src.width(), src.height()).expect("Bild > 0"),
    )
    .expect("Puffergröße passt")
}

/// Dreht ein Design-Bild ohne Skalierung in Bildspeicher-Ausrichtung.
pub fn design_to_framebuffer(design_img: &RgbaImage, rot: Rotation) -> RgbaImage {
    let design = Size {
        width: design_img.width(),
        height: design_img.height(),
    };
    let fb = design_size(design, rot);
    to_framebuffer_rgba(design_img, design, fb, rot)
}

fn to_framebuffer_rgba(img: &RgbaImage, design: Size, fb: Size, rot: Rotation) -> RgbaImage {
    let mut out = RgbaImage::new(fb.width, fb.height);
    for (dx, dy, px) in img.enumerate_pixels() {
        let (fx, fy) = design_to_fb(dx, dy, design, rot);
        out.put_pixel(fx, fy, *px);
    }
    out
}

/// Dreht ein Bildspeicher-Bild zurück in die Design-Ausrichtung (für Vorschauen).
pub fn framebuffer_to_design(fb_img: &RgbaImage, rot: Rotation) -> RgbaImage {
    let fb = Size {
        width: fb_img.width(),
        height: fb_img.height(),
    };
    let design = design_size(fb, rot);
    let mut out = RgbaImage::new(design.width, design.height);
    for dy in 0..design.height {
        for dx in 0..design.width {
            let (fx, fy) = design_to_fb(dx, dy, design, rot);
            out.put_pixel(dx, dy, *fb_img.get_pixel(fx, fy));
        }
    }
    out
}

fn to_framebuffer(canvas: &Pixmap, design: Size, fb: Size, rot: Rotation) -> RgbaImage {
    // Die Leinwand ist deckend (schwarzer Grund), vormultipliziert = normal.
    let src = canvas.data().as_chunks::<4>().0;
    let mut out = vec![0u8; (fb.width * fb.height * 4) as usize];
    let dst = out.as_chunks_mut::<4>().0;
    // Die Drehung ist affin: Start und Schrittweiten einmal bestimmen statt je Pixel.
    let (base, step_x, step_y) = steps(design, fb, rot);
    for dy in 0..design.height {
        let mut o = base + dy as isize * step_y;
        let row = &src[(dy * design.width) as usize..((dy + 1) * design.width) as usize];
        for p in row {
            dst[o as usize] = [p[0], p[1], p[2], 255];
            o += step_x;
        }
    }
    RgbaImage::from_raw(fb.width, fb.height, out).expect("Puffergröße passt")
}

#[cfg(test)]
mod native_tests {
    use super::*;

    #[test]
    fn full_framebuffer_source_is_squeezed_into_visible() {
        // Bildspeicher 10 × 4, sichtbar die ersten 8 Spalten: Die 10 Spalten der Quelle
        // werden auf 8 gestaucht, die rechte Kante bleibt sichtbar.
        let fb = Size {
            width: 10,
            height: 4,
        };
        let vis = Rect {
            x: 0,
            y: 0,
            width: 8,
            height: 4,
        };
        let mut src = RgbaImage::from_pixel(10, 4, Rgba([0, 0, 255, 255]));
        for y in 0..4 {
            src.put_pixel(9, y, Rgba([255, 0, 0, 255]));
        }
        let p = Placement {
            vendor_canvas: true,
            ..Placement::default()
        };
        let out = compose(&src, fb, vis, &p);
        assert!(out.get_pixel(7, 1).0[0] > 100, "rechte Kante sichtbar");
        assert_eq!(
            out.get_pixel(9, 0).0,
            [0, 0, 0, 255],
            "verdeckter Teil schwarz"
        );
    }

    #[test]
    fn other_full_framebuffer_content_stays_one_to_one() {
        // Kein TURZX-Theme: 1:1 an den Ursprung, der verdeckte Teil fällt weg.
        let fb = Size {
            width: 10,
            height: 4,
        };
        let vis = Rect {
            x: 0,
            y: 0,
            width: 8,
            height: 4,
        };
        let mut src = RgbaImage::from_pixel(10, 4, Rgba([0, 0, 255, 255]));
        src.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        let out = compose(&src, fb, vis, &Placement::default());
        assert_eq!(out.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(1, 0).0, [0, 0, 255, 255]);
        assert_eq!(out.get_pixel(9, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn full_framebuffer_without_hidden_edge_stays_one_to_one() {
        let fb = Size {
            width: 10,
            height: 4,
        };
        let vis = Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 4,
        };
        let mut src = RgbaImage::from_pixel(10, 4, Rgba([0, 0, 255, 255]));
        src.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        let out = compose(&src, fb, vis, &Placement::default());
        assert_eq!(out.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(1, 0).0, [0, 0, 255, 255]);
    }
}
