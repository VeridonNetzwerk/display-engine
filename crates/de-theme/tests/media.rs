// SPDX-License-Identifier: GPL-3.0-or-later
//! Music building blocks: cover layer and `{media.…}` in texts.

use de_sensors::media::NowPlaying;
use de_theme::{Package, Renderer, edit};

fn render(theme: de_theme::Theme, media: NowPlaying) -> image::RgbaImage {
    let mut r = Renderer::new(
        Package {
            theme,
            assets: Default::default(),
        },
        true,
    );
    r.set_media(Some(media));
    let values = [("media.progress".to_string(), 50.0)].into_iter().collect();
    r.render(&values, &de_theme::clock::now())
}

#[test]
fn music_player_shows_title_and_cover() {
    for (w, h) in [(800, 320), (480, 854)] {
        let mut theme = edit::blank(w, h, "Musik");
        theme.layers = edit::music_player(&theme.canvas);
        let empty = render(theme.clone(), NowPlaying::default());
        let mut song = NowPlaying::demo();
        assert_ne!(render(theme.clone(), song.clone()), empty, "Titel fehlt");

        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        song.cover = Some(std::sync::Arc::new(png.into_inner()));
        let img = render(theme.clone(), song);
        let de_theme::Layer::Cover { rect, .. } = theme.layers[0].layer else {
            panic!("erste Ebene ist das Cover");
        };
        let at = |fx: f32, fy: f32| {
            img.get_pixel(
                ((rect.x + rect.w * fx) * w as f32) as u32,
                ((rect.y + rect.h * fy) * h as f32) as u32,
            )
            .0
        };
        assert_eq!(at(0.5, 0.5), [255, 0, 0, 255]);
        assert_ne!(at(0.001, 0.001), [255, 0, 0, 255], "Ecke ist rund");
    }
}

#[test]
fn bar_takes_the_cover_color_and_mic_and_visualizer_draw() {
    let mut theme = edit::blank(800, 320, "Musik");
    theme.layers = edit::music_player(&theme.canvas);
    let mut song = NowPlaying::demo();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 0, 0, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    song.cover = Some(std::sync::Arc::new(png.into_inner()));
    let img = render(theme.clone(), song);
    let bar = theme.layers.last().unwrap().layer_rect();
    let p = img.get_pixel(
        ((bar.x + bar.w * 0.1) * 800.0) as u32,
        ((bar.y + bar.h * 0.5) * 320.0) as u32,
    );
    assert!(p[0] > 180 && p[1] < 40 && p[2] < 40, "{p:?}");

    let blank = render(edit::blank(800, 320, "Leer"), NowPlaying::default());
    let mut t = edit::blank(800, 320, "Mikro");
    t.layers = edit::mic_indicator(&t.canvas);
    assert_ne!(render(t, NowPlaying::default()), blank);
    let mut v = edit::blank(800, 320, "Pegel");
    v.layers = vec![edit::new_layer("visualizer", &v.canvas).unwrap().into()];
    assert_ne!(render(v, NowPlaying::default()), blank);
}

#[test]
fn effects_are_drawn() {
    let empty = edit::blank(480, 480, "x");
    let plain = render(empty.clone(), NowPlaying::default());
    for kind in ["rain", "snow", "leaves"] {
        let mut t = empty.clone();
        t.layers = vec![edit::new_layer(kind, &t.canvas).unwrap().into()];
        let img = render(t, NowPlaying::default());
        let changed = img
            .pixels()
            .zip(plain.pixels())
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 100, "{kind}: {changed}");
    }
}
