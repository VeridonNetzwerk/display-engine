// SPDX-License-Identifier: GPL-3.0-or-later
use de_devices::catalog::{Rect, Size};
use de_render::patterns::{RULER_COLORS, calibration, colors, ruler};

fn full(width: u32, height: u32) -> (Size, Rect) {
    (
        Size { width, height },
        Rect {
            x: 0,
            y: 0,
            width,
            height,
        },
    )
}

#[test]
fn ruler_has_size_and_pink_outermost_band_on_every_edge() {
    let (size, vis) = full(480, 1920);
    let img = ruler(size, vis);
    assert_eq!(img.dimensions(), (480, 1920));
    let pink = [255, 0, 255, 255];
    for (x, y) in [
        (0, 965),
        (479, 965),
        (240, 0),
        (240, 1919),
        (9, 965),
        (470, 965),
    ] {
        assert_eq!(img.get_pixel(x, y).0, pink, "({x}, {y})");
    }
}

#[test]
fn ruler_bands_follow_visible_area_and_outside_is_white() {
    // TURZX 9,2": Bildspeicher 480 × 1920, sichtbar nur die ersten 462 Spalten.
    let img = ruler(
        Size {
            width: 480,
            height: 1920,
        },
        Rect {
            x: 0,
            y: 0,
            width: 462,
            height: 1920,
        },
    );
    assert_eq!(
        img.get_pixel(461, 965).0,
        [255, 0, 255, 255],
        "letzte sichtbare Spalte"
    );
    assert_eq!(img.get_pixel(462, 965).0, [255; 4], "außerhalb weiß");
    assert_eq!(img.get_pixel(479, 965).0, [255; 4]);
}

#[test]
fn ruler_bands_change_every_ten_pixels_from_the_edge() {
    let (size, vis) = full(1920, 480);
    let img = ruler(size, vis);
    let c = |x, y| {
        let p = img.get_pixel(x, y).0;
        [p[0], p[1], p[2]]
    };
    // Rechter Rand: Abstand 0–9 Pink, 10–19 Gelb, 20–29 Cyan, 30–39 Grün, danach Hintergrund.
    for (d, want) in [
        (0, 0),
        (9, 0),
        (10, 1),
        (19, 1),
        (20, 2),
        (29, 2),
        (30, 3),
        (39, 3),
    ] {
        assert_eq!(c(1919 - d, 100), RULER_COLORS[want], "Abstand {d}");
    }
    assert_eq!(c(1919 - 40, 100), [24, 24, 32]);
    // Oberer Rand genauso.
    assert_eq!(c(900, 15), RULER_COLORS[1]);
    assert_eq!(c(900, 25), RULER_COLORS[2]);
    // Legende in der Mitte enthält jede Streifenfarbe.
    let mid: Vec<[u8; 3]> = (0..1920).map(|x| c(x, 240)).collect();
    for col in RULER_COLORS {
        assert!(mid[100..1820].contains(&col), "Legende {col:?}");
    }
}

#[test]
fn calibration_gamma_has_lines_and_gray_patch_inside_visible_area() {
    let design = Size {
        width: 1920,
        height: 480,
    };
    let vis = Rect {
        x: 0,
        y: 18,
        width: 1920,
        height: 462,
    };
    let img = calibration(design, vis, 0);
    assert_eq!(img.dimensions(), (1920, 480));
    // Außerhalb des sichtbaren Bereichs schwarz.
    assert_eq!(img.get_pixel(100, 5).0, [0, 0, 0, 255]);
    // Linien wechseln zwischen Schwarz und Weiß.
    let (a, b) = (img.get_pixel(100, 40).0, img.get_pixel(100, 41).0);
    assert_ne!(a, b);
    assert!(a == [255; 4] || b == [255; 4]);
    // Mittelfeld grau 186.
    assert_eq!(img.get_pixel(960, 249).0, [186, 186, 186, 255]);
}

#[test]
fn calibration_channel_rows_use_one_channel_each() {
    let design = Size {
        width: 1920,
        height: 480,
    };
    let vis = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 480,
    };
    let img = calibration(design, vis, 1);
    assert_eq!(img.get_pixel(960, 80).0, [186, 0, 0, 255]);
    assert_eq!(img.get_pixel(960, 240).0, [0, 186, 0, 255]);
    assert_eq!(img.get_pixel(960, 400).0, [0, 0, 186, 255]);
}

#[test]
fn calibration_grays_and_steps_are_neutral() {
    let design = Size {
        width: 1920,
        height: 480,
    };
    let vis = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 480,
    };
    let grays = calibration(design, vis, 2);
    for x in (60..1920).step_by(240) {
        let p = grays.get_pixel(x, 240).0;
        assert!(p[0] == p[1] && p[1] == p[2], "x {x}: {p:?}");
    }
    assert_eq!(grays.get_pixel(1900, 240).0, [255; 4]);
    let steps = calibration(design, vis, 3);
    assert_eq!(
        steps.get_pixel(60, 100).0,
        [255, 0, 0, 255],
        "Rot oben links"
    );
    assert_eq!(
        steps.get_pixel(60 + 240, 300).0,
        [6, 6, 6, 255],
        "zweite dunkle Stufe"
    );
    assert_eq!(steps.get_pixel(1900, 460).0, [255; 4], "hellste Stufe");
}

#[test]
fn colors_marks_visible_corners() {
    let design = Size {
        width: 1920,
        height: 480,
    };
    let vis = Rect {
        x: 0,
        y: 18,
        width: 1920,
        height: 462,
    };
    let img = colors(design, vis);
    assert_eq!(img.dimensions(), (1920, 480));
    assert_eq!(
        img.get_pixel(5, 18 + 5).0,
        [255, 40, 40, 255],
        "oben links rot"
    );
    assert_eq!(
        img.get_pixel(1914, 18 + 5).0,
        [40, 220, 60, 255],
        "oben rechts grün"
    );
    assert_eq!(
        img.get_pixel(5, 474).0,
        [40, 110, 255, 255],
        "unten links blau"
    );
    assert_eq!(
        img.get_pixel(1914, 474).0,
        [255, 210, 0, 255],
        "unten rechts gelb"
    );
}
