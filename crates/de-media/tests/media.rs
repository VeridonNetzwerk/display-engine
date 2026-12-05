// SPDX-License-Identifier: GPL-3.0-or-later
use de_media::{FrameSource, MediaError, MediaKind, kind_of};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("de-media-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write_gif(path: &Path, colors: &[[u8; 3]], delay_ms: u32) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = GifEncoder::new(f);
    enc.set_repeat(Repeat::Infinite).unwrap();
    for c in colors {
        let img = RgbaImage::from_pixel(8, 6, Rgba([c[0], c[1], c[2], 255]));
        enc.encode_frame(Frame::from_parts(
            img,
            0,
            0,
            Delay::from_numer_denom_ms(delay_ms, 1),
        ))
        .unwrap();
    }
}

fn close(a: &Rgba<u8>, b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a.0[i] as i32 - b[i] as i32).abs() <= tol)
}

#[test]
fn kinds_by_extension() {
    assert_eq!(kind_of(Path::new("a.GIF")), Some(MediaKind::Gif));
    assert_eq!(kind_of(Path::new("a.mp4")), Some(MediaKind::Video));
    assert_eq!(kind_of(Path::new("a.jpeg")), Some(MediaKind::Image));
    assert_eq!(kind_of(Path::new("a.txt")), None);
}

#[test]
fn gif_plays_and_loops() {
    let d = tmp("gif");
    let p = d.join("a.gif");
    write_gif(&p, &[[255, 0, 0], [0, 0, 255]], 70);
    let mut src = de_media::open(&p).unwrap();
    let f1 = src.next_frame().unwrap();
    assert_eq!(f1.image.dimensions(), (8, 6));
    assert!(close(f1.image.get_pixel(0, 0), [255, 0, 0], 8));
    assert_eq!(f1.delay, Duration::from_millis(70));
    let f2 = src.next_frame().unwrap();
    assert!(close(f2.image.get_pixel(0, 0), [0, 0, 255], 8));
    // Schleife: wieder rot
    let f3 = src.next_frame().unwrap();
    assert!(close(f3.image.get_pixel(0, 0), [255, 0, 0], 8));
}

#[test]
fn gif_zero_delay_means_100ms() {
    let d = tmp("gif0");
    let p = d.join("a.gif");
    write_gif(&p, &[[0, 255, 0]], 0);
    let mut src = de_media::open(&p).unwrap();
    assert_eq!(src.next_frame().unwrap().delay, Duration::from_millis(100));
}

#[test]
fn missing_and_broken_files() {
    let d = tmp("bad");
    assert!(matches!(
        de_media::open(&d.join("fehlt.gif")),
        Err(MediaError::Missing(_))
    ));
    let p = d.join("kaputt.gif");
    std::fs::write(&p, b"kein gif").unwrap();
    assert!(matches!(de_media::open(&p), Err(MediaError::Unreadable(_))));
    let v = d.join("kaputt.mp4");
    std::fs::write(&v, b"kein video").unwrap();
    assert!(matches!(de_media::open(&v), Err(MediaError::Unreadable(_))));
    assert!(matches!(
        de_media::open(&d.join("fehlt.mp4")),
        Err(MediaError::Missing(_))
    ));
}

#[test]
fn slideshow_cycles_and_skips_broken() {
    let d = tmp("slides");
    RgbaImage::from_pixel(4, 4, Rgba([255, 0, 0, 255]))
        .save(d.join("1.png"))
        .unwrap();
    std::fs::write(d.join("2.png"), b"kaputt").unwrap();
    RgbaImage::from_pixel(4, 4, Rgba([0, 255, 0, 255]))
        .save(d.join("3.png"))
        .unwrap();
    std::fs::write(d.join("notiz.txt"), b"x").unwrap();
    let mut s = de_media::slideshow::Slideshow::open(&d, Duration::from_secs(5)).unwrap();
    assert_eq!(s.len(), 3);
    let a = s.next_frame().unwrap();
    assert_eq!(a.delay, Duration::from_secs(5));
    assert_eq!(a.image.get_pixel(0, 0), &Rgba([255, 0, 0, 255]));
    assert_eq!(
        s.next_frame().unwrap().image.get_pixel(0, 0),
        &Rgba([0, 255, 0, 255])
    );
    assert_eq!(
        s.next_frame().unwrap().image.get_pixel(0, 0),
        &Rgba([255, 0, 0, 255])
    );
}

#[test]
fn slideshow_empty_folder() {
    let d = tmp("leer");
    assert!(matches!(
        de_media::slideshow::Slideshow::open(&d, Duration::from_secs(5)),
        Err(MediaError::Empty)
    ));
}

#[cfg(windows)]
#[test]
fn video_decodes_colors_timing_and_loops() {
    let d = tmp("video");
    let p = d.join("test.mp4");
    let mut colors = vec![[220, 30, 30]; 5];
    colors.extend(vec![[30, 30, 220]; 5]);
    de_media::video::write_test_video(&p, 320, 256, 10, &colors).unwrap();

    let first = de_media::first_frame(&p).unwrap();
    assert_eq!(first.dimensions(), (320, 256));

    let mut src = de_media::open(&p).unwrap();
    let mut got = Vec::new();
    for _ in 0..10 {
        let f = src.next_frame().unwrap();
        assert_eq!(f.image.dimensions(), (320, 256));
        let ms = f.delay.as_millis();
        assert!((90..=110).contains(&ms), "Bilddauer {ms} ms");
        got.push(*f.image.get_pixel(160, 128));
    }
    assert!(
        close(&got[0], [220, 30, 30], 40),
        "erstes Bild {:?}",
        got[0]
    );
    assert!(
        close(&got[9], [30, 30, 220], 40),
        "letztes Bild {:?}",
        got[9]
    );
    assert_eq!(got[0].0[3], 255);
    // Schleife: nach dem Ende wieder rot
    let again = src.next_frame().unwrap();
    assert!(close(again.image.get_pixel(160, 128), [220, 30, 30], 40));
}
