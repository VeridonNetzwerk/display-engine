// SPDX-License-Identifier: GPL-3.0-or-later
use de_devices::catalog::Catalog;
use de_render::{Placement, Rotation};
use de_ui::anim::{Layers, MediaAnimation, Source};
use de_ui::engine::Animation;
use image::codecs::gif::GifEncoder;
use image::{Delay, Frame, Rgba, RgbaImage};
use std::time::Duration;

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("de-ui-anim-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn gif_animation_gives_framebuffer_frames_with_foreground() {
    let d = tmp("gif");
    let p = d.join("a.gif");
    {
        let mut enc = GifEncoder::new(std::fs::File::create(&p).unwrap());
        for c in [[255u8, 0, 0], [0, 255, 0]] {
            let img = RgbaImage::from_pixel(40, 10, Rgba([c[0], c[1], c[2], 255]));
            enc.encode_frame(Frame::from_parts(
                img,
                0,
                0,
                Delay::from_numer_denom_ms(80, 1),
            ))
            .unwrap();
        }
    }
    let model = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    // Vordergrund: linke Hälfte weiß, rechte durchsichtig (Design 1920×480 bei 90°).
    let fg = RgbaImage::from_fn(1920, 480, |x, _| {
        if x < 960 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });
    let placement = Placement {
        rotation: Rotation::R90,
        ..Placement::default()
    };
    let mut a = MediaAnimation::new(Source::File(p), Layers::new(model, placement, Some(&fg)));
    let (f1, d1) = a.next().unwrap();
    assert_eq!(f1.dimensions(), (480, 1920));
    assert_eq!(d1, Duration::from_millis(80));
    let colors: std::collections::HashSet<[u8; 3]> = f1
        .pixels()
        .map(|p| [p.0[0] / 32, p.0[1] / 32, p.0[2] / 32])
        .collect();
    assert!(colors.contains(&[7, 7, 7]), "Vordergrund weiß fehlt");
    assert!(colors.contains(&[7, 0, 0]), "Inhalt rot fehlt");
    let (f2, _) = a.next().unwrap();
    assert!(
        f2.pixels().any(|p| p.0[1] > 200 && p.0[0] < 50),
        "zweites Bild grün"
    );
}

#[test]
fn missing_file_is_an_error_not_a_panic() {
    let model = Catalog::builtin().find("turzx-9.2-usb").unwrap().clone();
    let mut a = MediaAnimation::new(
        Source::File(tmp("weg").join("fehlt.mp4")),
        Layers::new(model, Placement::default(), None),
    );
    assert!(a.next().is_err());
}
