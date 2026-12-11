// SPDX-License-Identifier: GPL-3.0-or-later
use de_devices::catalog::{Catalog, Rect, Size};
use de_render::{
    Fit, Placement, Rotation, blend_over, compose, compose_layer, design_size, visible_in_design,
};
use image::{Rgba, RgbaImage};

const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);
const GREEN: Rgba<u8> = Rgba([0, 255, 0, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

fn full(w: u32, h: u32) -> (Size, Rect) {
    (
        Size {
            width: w,
            height: h,
        },
        Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
    )
}

fn p(fit: Fit) -> Placement {
    Placement {
        fit,
        ..Placement::default()
    }
}

fn close(a: Rgba<u8>, b: Rgba<u8>) -> bool {
    a.0.iter().zip(b.0.iter()).all(|(x, y)| x.abs_diff(*y) <= 8)
}

#[test]
fn fill_crops_center() {
    let src = RgbaImage::from_pixel(200, 100, RED);
    let (fb, vis) = full(100, 100);
    let out = compose(&src, fb, vis, &p(Fit::Fill));
    assert_eq!(out.dimensions(), (100, 100));
    assert!(out.pixels().all(|px| close(*px, RED)));
}

#[test]
fn contain_letterboxes() {
    let src = RgbaImage::from_pixel(200, 100, RED);
    let (fb, vis) = full(100, 100);
    let out = compose(&src, fb, vis, &p(Fit::Contain));
    assert!(close(*out.get_pixel(50, 5), BLACK));
    assert!(close(*out.get_pixel(50, 50), RED));
    assert!(close(*out.get_pixel(50, 95), BLACK));
}

#[test]
fn stretch_fills() {
    let src = RgbaImage::from_pixel(200, 100, RED);
    let (fb, vis) = full(100, 100);
    let out = compose(&src, fb, vis, &p(Fit::Stretch));
    assert!(close(*out.get_pixel(0, 0), RED));
    assert!(close(*out.get_pixel(99, 99), RED));
}

#[test]
fn rotation_swaps_design_size() {
    let fb = Size {
        width: 480,
        height: 1920,
    };
    assert_eq!(design_size(fb, Rotation::R0), fb);
    assert_eq!(
        design_size(fb, Rotation::R90),
        Size {
            width: 1920,
            height: 480
        }
    );
    assert_eq!(design_size(fb, Rotation::R180), fb);
    assert_eq!(
        design_size(fb, Rotation::R270),
        Size {
            width: 1920,
            height: 480
        }
    );
}

#[test]
fn rotation_corner_mapping() {
    // Bildspeicher 40×20; Markierung oben links im Design.
    let (fb, vis) = full(40, 20);
    let cases = [
        (Rotation::R0, (0, 0)),
        (Rotation::R90, (39, 0)),
        (Rotation::R180, (39, 19)),
        (Rotation::R270, (0, 19)),
    ];
    for (rot, (fx, fy)) in cases {
        let d = design_size(fb, rot);
        let mut src = RgbaImage::from_pixel(d.width, d.height, BLACK);
        for y in 0..4 {
            for x in 0..4 {
                src.put_pixel(x, y, RED);
            }
        }
        let out = compose(
            &src,
            fb,
            vis,
            &Placement {
                fit: Fit::Stretch,
                rotation: rot,
                ..Placement::default()
            },
        );
        assert_eq!(out.dimensions(), (40, 20), "{rot:?}");
        assert!(
            close(*out.get_pixel(fx, fy), RED),
            "{rot:?}: Ecke ({fx},{fy}) nicht rot"
        );
        let (ox, oy) = (39 - fx, 19 - fy);
        assert!(
            close(*out.get_pixel(ox, oy), BLACK),
            "{rot:?}: Gegenecke nicht schwarz"
        );
    }
}

#[test]
fn zoom_200_shows_center() {
    let mut src = RgbaImage::from_pixel(100, 100, RED);
    for y in 0..100 {
        for x in 50..100 {
            src.put_pixel(x, y, BLUE);
        }
    }
    let (fb, vis) = full(100, 100);
    let out = compose(
        &src,
        fb,
        vis,
        &Placement {
            zoom: 2.0,
            ..Placement::default()
        },
    );
    assert!(close(*out.get_pixel(10, 50), RED));
    assert!(close(*out.get_pixel(90, 50), BLUE));
    assert!(
        close(*out.get_pixel(0, 0), RED),
        "Zoom darf keinen schwarzen Rand erzeugen"
    );
}

#[test]
fn offset_moves_image() {
    let src = RgbaImage::from_pixel(100, 50, RED);
    let (fb, vis) = full(100, 100);
    let out = compose(
        &src,
        fb,
        vis,
        &Placement {
            fit: Fit::Contain,
            offset: (0, 25),
            ..Placement::default()
        },
    );
    assert!(close(*out.get_pixel(50, 30), BLACK));
    assert!(close(*out.get_pixel(50, 90), RED));
}

#[test]
fn visible_in_design_matches_libre_panel_note_for_92() {
    // Ausgabe 464 (TurzxOpenSource): im Querformat liegt der verdeckte Streifen in den oberen
    // 16 Zeilen.
    let m = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let v = visible_in_design(m.visible, m.framebuffer, Rotation::R90);
    assert_eq!(
        v,
        Rect {
            x: 0,
            y: 16,
            width: 1920,
            height: 464
        }
    );
}

#[test]
fn hidden_strip_stays_black_on_92() {
    let m = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let src = RgbaImage::from_pixel(1920, 480, RED);
    let out = compose(
        &src,
        m.framebuffer,
        m.visible,
        &Placement {
            rotation: Rotation::R90,
            ..Placement::default()
        },
    );
    assert_eq!(out.dimensions(), (480, 1920));
    for y in [0, 960, 1919] {
        assert!(close(*out.get_pixel(0, y), RED));
        assert!(close(*out.get_pixel(463, y), RED));
        assert!(close(*out.get_pixel(464, y), BLACK));
        assert!(close(*out.get_pixel(479, y), BLACK));
    }
}

#[test]
fn vendor_canvas_is_squeezed_not_cut_on_92() {
    // Hersteller-Theme 1920 × 480: oben ein blauer, unten ein grüner Streifen. Beide müssen
    // sichtbar bleiben (gestaucht auf 464), statt dass oben 16 Zeilen wegfallen.
    let m = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let mut src = RgbaImage::from_pixel(1920, 480, RED);
    for y in 0..32 {
        for x in 0..1920 {
            src.put_pixel(x, y, BLUE);
            src.put_pixel(x, 479 - y, GREEN);
        }
    }
    let out = compose(
        &src,
        m.framebuffer,
        m.visible,
        &Placement {
            rotation: Rotation::R90,
            vendor_canvas: true,
            ..Placement::default()
        },
    );
    // Design-Zeile 0 liegt jetzt am oberen Rand des sichtbaren Bereichs (Spalte 463).
    assert!(close(*out.get_pixel(460, 960), BLUE));
    assert!(close(*out.get_pixel(3, 960), GREEN));
    assert!(close(*out.get_pixel(240, 960), RED));
    assert!(close(*out.get_pixel(470, 960), BLACK));
}

#[test]
fn transparent_source_becomes_black() {
    let src = RgbaImage::from_pixel(10, 10, Rgba([255, 255, 255, 0]));
    let (fb, vis) = full(10, 10);
    let out = compose(&src, fb, vis, &Placement::default());
    assert!(out.pixels().all(|px| close(*px, BLACK)));
}

#[test]
fn foreground_layer_keeps_transparency_and_follows_rotation() {
    let half =
        |right: Rgba<u8>| RgbaImage::from_fn(20, 10, |x, _| if x < 10 { BLUE } else { right });
    let fb = Size {
        width: 10,
        height: 20,
    };
    let vis = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 20,
    };
    let opaque = compose(
        &half(RED),
        fb,
        vis,
        &Placement {
            fit: Fit::Contain,
            rotation: Rotation::R90,
            ..Placement::default()
        },
    );
    let layer = compose_layer(&half(Rgba([0, 0, 0, 0])), fb, vis, Rotation::R90);
    assert_eq!(layer.dimensions(), (10, 20));
    for (x, y, px) in layer.enumerate_pixels() {
        let o = *opaque.get_pixel(x, y);
        if close(o, BLUE) {
            assert!(close(*px, BLUE), "({x},{y}) {px:?}");
        } else if close(o, RED) {
            assert!(px.0[3] < 8, "({x},{y}) muss durchsichtig sein: {px:?}");
        }
    }
}

#[test]
fn blend_over_mixes_by_alpha() {
    let mut base = RgbaImage::from_pixel(2, 1, RED);
    let mut top = RgbaImage::new(2, 1);
    top.put_pixel(0, 0, Rgba([0, 0, 255, 128]));
    top.put_pixel(1, 0, Rgba([0, 0, 255, 0]));
    blend_over(&mut base, &top);
    assert!(close(*base.get_pixel(0, 0), Rgba([127, 0, 128, 255])));
    assert_eq!(*base.get_pixel(1, 0), RED);
}

#[test]
fn unscaled_fast_path_matches_general_path() {
    // 1:1 und ganzzahlig verschoben nimmt den schnellen Weg. Mit Alpha 254 geht dasselbe Bild
    // den allgemeinen Weg; beide müssen (bis auf Rundung) gleich sein.
    let pattern = |a: u8| {
        RgbaImage::from_fn(30, 14, |x, y| {
            Rgba([(x * 8) as u8, (y * 17) as u8, ((x + y) * 5) as u8, a])
        })
    };
    let fb = Size {
        width: 16,
        height: 40,
    };
    let vis = Rect {
        x: 2,
        y: 3,
        width: 12,
        height: 30,
    };
    for rot in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
        for offset in [(0, 0), (3, -2), (-40, 0)] {
            let pl = Placement {
                fit: Fit::Fill,
                zoom: 1.0,
                offset,
                rotation: rot,
                vendor_canvas: false,
            };
            let design = design_size(fb, rot);
            let v = visible_in_design(vis, fb, rot);
            let src_w = v.width.max(30);
            let src_h = v.height.max(14);
            // Quelle so groß, dass Füllen genau 1:1 ergibt.
            let fast_src =
                RgbaImage::from_fn(src_w, src_h, |x, y| *pattern(255).get_pixel(x % 30, y % 14));
            let slow_src =
                RgbaImage::from_fn(src_w, src_h, |x, y| *pattern(254).get_pixel(x % 30, y % 14));
            let fast = compose(&fast_src, fb, vis, &pl);
            let slow = compose(&slow_src, fb, vis, &pl);
            assert_eq!(design_size(fb, rot), design);
            for (a, b) in fast.pixels().zip(slow.pixels()) {
                assert!(
                    a.0.iter().zip(b.0.iter()).all(|(x, y)| x.abs_diff(*y) <= 2),
                    "{rot:?} {offset:?}: {a:?} vs {b:?}"
                );
            }
        }
    }
}

#[test]
fn scaled_fast_path_matches_general_path() {
    // Deckend → eigener bilinearer Weg; Alpha 254 → allgemeiner Weg (tiny-skia).
    // Bis auf Rundung und den Rand müssen beide gleich aussehen.
    let make = |a: u8| {
        RgbaImage::from_fn(40, 24, |x, y| {
            Rgba([
                (x * 6) as u8,
                (y * 10) as u8,
                ((x * 3 + y * 4) % 256) as u8,
                a,
            ])
        })
    };
    let fb = Size {
        width: 48,
        height: 160,
    };
    let vis = Rect {
        x: 0,
        y: 4,
        width: 46,
        height: 150,
    };
    for rot in [Rotation::R0, Rotation::R90, Rotation::R270] {
        for (fit, zoom, offset) in [
            (Fit::Fill, 1.0, (0, 0)),
            (Fit::Contain, 1.0, (0, 0)),
            (Fit::Stretch, 1.0, (0, 0)),
            (Fit::Fill, 1.7, (5, -3)),
        ] {
            let pl = Placement {
                fit,
                zoom,
                offset,
                rotation: rot,
                vendor_canvas: false,
            };
            let fast = compose(&make(255), fb, vis, &pl);
            let slow = compose(&make(254), fb, vis, &pl);
            let off = fast
                .pixels()
                .zip(slow.pixels())
                .filter(|(a, b)| a.0.iter().zip(b.0.iter()).any(|(x, y)| x.abs_diff(*y) > 10))
                .count();
            let total = (fb.width * fb.height) as usize;
            assert!(
                off * 100 < total * 3,
                "{rot:?} {fit:?} {zoom}: {off} von {total} Pixeln weichen ab"
            );
        }
    }
}

#[test]
fn contain_keeps_exact_canvas_one_to_one_on_92() {
    // Themes stehen auf „Einpassen“. Ein Theme in genau der Leinwandgröße muss trotzdem
    // 1:1 erscheinen wie mit „Füllen“ (nicht um den verdeckten Rand verkleinert).
    let m = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let src = RgbaImage::from_pixel(1920, 480, RED);
    let place = |fit| Placement {
        fit,
        rotation: Rotation::R90,
        ..Placement::default()
    };
    let a = compose(&src, m.framebuffer, m.visible, &place(Fit::Fill));
    let b = compose(&src, m.framebuffer, m.visible, &place(Fit::Contain));
    assert_eq!(a, b);
}

#[test]
fn small_theme_is_shown_whole_with_contain() {
    // 3,5″-Theme (480 × 320, 3:2) auf einem 4:1-Display: ganz sichtbar, links und rechts schwarz.
    let mut src = RgbaImage::from_pixel(480, 320, RED);
    for x in 0..480 {
        src.put_pixel(x, 0, BLUE);
        src.put_pixel(x, 319, GREEN);
    }
    let (fb, vis) = full(1920, 480);
    let out = compose(&src, fb, vis, &p(Fit::Contain));
    assert!(close(*out.get_pixel(960, 0), BLUE), "obere Kante bleibt");
    assert!(
        close(*out.get_pixel(960, 479), GREEN),
        "untere Kante bleibt"
    );
    assert!(close(*out.get_pixel(100, 240), BLACK));
    assert!(close(*out.get_pixel(960, 240), RED));
}
