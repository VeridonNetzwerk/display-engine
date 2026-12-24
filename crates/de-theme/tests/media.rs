// SPDX-License-Identifier: GPL-3.0-or-later
//! Musik-Bausteine: Cover-Ebene und `{media.…}` in Texten.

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
    r.render(&Default::default(), &de_theme::clock::now())
}

#[test]
fn music_player_shows_title_and_cover() {
    for (w, h) in [(800, 320), (480, 854)] {
        let mut theme = edit::blank(w, h, "Musik");
        theme.layers = edit::music_player(&theme.canvas)
            .into_iter()
            .map(Into::into)
            .collect();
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
