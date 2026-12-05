// SPDX-License-Identifier: GPL-3.0-or-later
//! Bilder einzelner Dialoge ohne Bildschirm (Slint-Software-Renderer), zum Prüfen des Layouts.
//!
//! `DE_SNAPSHOT_DIR=… cargo test -p de-ui --bin display-engine snapshot -- --ignored --test-threads=1`
//! schreibt `share-form.png`, `share-terms.png` usw. dorthin.

use crate::{AppWindow, Dc, DcItem, Sh, ShQ, T, TileData};
use de_ui::i18n;
use slint::Rgb8Pixel;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn grab(win: &MinimalSoftwareWindow, size: (u32, u32), path: &std::path::Path) {
    slint::platform::update_timers_and_animations();
    win.request_redraw();
    let mut buf = vec![Rgb8Pixel::default(); (size.0 * size.1) as usize];
    win.draw_if_needed(|r| {
        r.render(&mut buf, size.0 as usize);
    });
    let raw: Vec<u8> = buf.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    image::RgbImage::from_raw(size.0, size.1, raw)
        .expect("Puffergröße")
        .save(path)
        .expect("PNG schreiben");
}

fn strings(v: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>(),
    ))
}

#[test]
#[ignore = "schreibt Bilder; nur von Hand"]
fn snapshot_share_dialog() {
    let Ok(dir) = std::env::var("DE_SNAPSHOT_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let size = (1320, 820);
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(win.clone()))).expect("Plattform");
    win.set_size(slint::PhysicalSize::new(size.0, size.1));
    i18n::set(i18n::Lang::De);
    let w = AppWindow::new().expect("Fenster");
    w.global::<T>()
        .on_tr(|key, _| SharedString::from(i18n::t(key.as_str())));
    w.show().expect("zeigen");
    let g = w.global::<Sh>();
    g.set_theme_name("Neon Anime".into());
    g.set_title("Neon Anime".into());
    g.set_login("someone".into());
    g.set_categories(strings(&["Gaming", "Anime", "Sci-Fi"]));
    g.set_category(1);
    g.set_colors(strings(&["Keine Angabe", "Rot"]));
    let qs = ["anime", "character"].map(|k| ShQ {
        key: k.into(),
        label: i18n::t(&format!("sh.q.anime.{k}")).into(),
        hint: i18n::t(&format!("sh.qh.anime.{k}")).into(),
        value: "".into(),
    });
    g.set_questions(ModelRc::new(VecModel::from(qs.to_vec())));
    g.set_origin("TURZX (.turtheme)".into());
    g.set_stage(3);
    g.set_open(true);
    grab(&win, size, &dir.join("share-form.png"));
    // Ans Ende des Formulars rollen.
    for _ in 0..10 {
        win.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(550.0, 500.0),
            delta_x: 0.0,
            delta_y: -200.0,
        });
    }
    grab(&win, size, &dir.join("share-form-end.png"));
    g.set_terms_open(true);
    grab(&win, size, &dir.join("share-terms.png"));
    g.set_terms_open(false);
    g.set_open(false);

    // Bibliothek: Kacheln und Vollansicht mit breitem, quadratischem und hohem Bild.
    let pic = |w: u32, h: u32, c: [u8; 3]| {
        let img = image::RgbaImage::from_fn(w, h, |x, y| {
            let t = (x + y) as f32 / (w + h) as f32;
            image::Rgba([
                (c[0] as f32 * t) as u8,
                (c[1] as f32 * t) as u8,
                (c[2] as f32 * (1.0 - t)) as u8 / 2 + 40,
                255,
            ])
        });
        slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
            img.as_raw(),
            w,
            h,
        ))
    };
    let tiles: Vec<TileData> = [
        ("Breites Theme 1920 x 480", 1280, 320, [255, 80, 200]),
        ("Quadrat", 480, 480, [80, 255, 120]),
        ("Hochkant 480 x 1920", 320, 1280, [255, 200, 60]),
    ]
    .iter()
    .enumerate()
    .map(|(i, (t, w, h, c))| TileData {
        id: i as i32 + 1,
        title: (*t).into(),
        thumb: pic(*w, *h, *c),
        has_thumb: true,
        kind: if i == 0 { "THEME".into() } else { "".into() },
        fit: if i == 2 { 2 } else { 0 },
        on_display: i == 0,
        aspect: *w as f32 / *h as f32,
        ..Default::default()
    })
    .collect();
    w.set_library_count(tiles.len() as i32);
    w.set_tiles(ModelRc::new(VecModel::from(tiles.clone())));
    w.set_tab(0);
    grab(&win, size, &dir.join("library-tiles.png"));
    w.set_lib_full_view(true);
    grab(&win, size, &dir.join("library-full.png"));

    // Entdecken in der Vollansicht.
    let items: Vec<DcItem> = tiles
        .iter()
        .map(|t| DcItem {
            id: format!("t{}", t.id).into(),
            title: t.title.clone(),
            author: "someone".into(),
            preview: t.thumb.clone(),
            has_preview: true,
            fits: true,
            aspect: t.aspect,
            up: 3,
            screen_short: "8,8 / 9,2 Zoll".into(),
            ..Default::default()
        })
        .collect();
    let d = w.global::<Dc>();
    d.set_items(ModelRc::new(VecModel::from(items)));
    d.set_state(2);
    d.set_full_view(true);
    w.set_tab(1);
    grab(&win, size, &dir.join("discover-full.png"));
}
