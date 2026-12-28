// SPDX-License-Identifier: GPL-3.0-or-later
//! Bilder einzelner Dialoge ohne Bildschirm (Slint-Software-Renderer), zum Prüfen des Layouts.
//!
//! `DE_SNAPSHOT_DIR=… cargo test -p de-ui --bin display-engine snapshot -- --ignored --test-threads=1`
//! schreibt `share-form.png`, `share-terms.png` usw. dorthin.

use crate::i18n::{t, tf};
use crate::{AppWindow, Dc, DcCat, DcItem, Ed, EdField, EdLayer, Sh, ShOpt, ShQ, T, TileData};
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

/// Farbübergänge (Tag/Nacht) zu Ende laufen lassen, damit der Schnappschuss nicht
/// eine Zwischenfarbe zeigt.
fn settle() {
    slint::platform::update_timers_and_animations();
    std::thread::sleep(std::time::Duration::from_millis(450));
    slint::platform::update_timers_and_animations();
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
    // README-Bilder sind englisch.
    i18n::set(if std::env::var_os("DE_README_PREVIEWS").is_some() {
        i18n::Lang::En
    } else {
        i18n::Lang::De
    });
    let w = AppWindow::new().expect("Fenster");
    crate::scene::apply(&w);
    w.global::<T>()
        .on_tr(|key, _| SharedString::from(i18n::t(key.as_str())));
    w.show().expect("zeigen");
    let g = w.global::<Sh>();
    g.set_theme_name("Neon Anime".into());
    g.set_title("Neon Anime".into());
    g.set_login("someone".into());
    g.set_cats(strings(&["Anime", "Musik"]));
    let qs = ["anime", "character"].map(|k| ShQ {
        key: k.into(),
        label: i18n::t(&format!("sh.q.anime.{k}")).into(),
        hint: i18n::t(&format!("sh.qh.anime.{k}")).into(),
        values: if k == "anime" {
            strings(&["Genshin Impact", "Frieren"])
        } else {
            Default::default()
        },
        text: if k == "anime" {
            "hon".into()
        } else {
            "".into()
        },
        options: ModelRc::new(VecModel::from(if k == "anime" {
            vec![
                ShOpt {
                    text: "Honkai Impact 3rd".into(),
                    count: 4,
                    likes: 17,
                    new: false,
                },
                ShOpt {
                    text: "Honkai: Star Rail".into(),
                    count: 1,
                    likes: 1,
                    new: false,
                },
                ShOpt {
                    text: "hon".into(),
                    count: 0,
                    likes: 0,
                    new: true,
                },
            ]
        } else {
            vec![]
        })),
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
        sub: format!("{w} × {h}").into(),
        fit: if i == 2 { 2 } else { 0 },
        on_display: i == 0,
        fav: i == 1,
        aspect: *w as f32 / *h as f32,
        ..Default::default()
    })
    .collect();
    w.set_library_count(tiles.len() as i32);
    w.set_tiles(ModelRc::new(VecModel::from(tiles.clone())));
    w.set_tab(0);
    grab(&win, size, &dir.join("library-tiles.png"));
    let card = |name: &str, screen: &str, aspect: f32, status, connected| crate::DeviceCardData {
        key: "CT92INCH".into(),
        name: name.into(),
        usb: "USB 1cbe:0092".into(),
        screen: screen.into(),
        aspect,
        status,
        connected,
        ..Default::default()
    };
    w.set_devices(ModelRc::new(VecModel::from(vec![
        card("TURZX 9.2″", "1920 × 462", 4.16, 0, true),
        card("Other display", "480 × 320", 1.5, 2, false),
    ])));
    w.set_tab(3);
    grab(&win, size, &dir.join("devices.png"));
    w.set_tab(0);
    w.global::<crate::Vw>().set_right_collapsed(true);
    grab(&win, size, &dir.join("library-collapsed.png"));
    w.global::<crate::Vw>().set_right_collapsed(false);
    let picked: Vec<TileData> = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| TileData {
            checked: i != 1,
            ..t.clone()
        })
        .collect();
    w.set_tiles(ModelRc::new(VecModel::from(picked)));
    w.set_checked_count(2);
    grab(&win, size, &dir.join("library-checked.png"));
    w.set_checked_count(0);
    w.set_tiles(ModelRc::new(VecModel::from(tiles.clone())));
    w.set_lib_full_view(true);
    grab(&win, size, &dir.join("library-full.png"));
    // Ausgewählt, Display hochkant (464 × 1920) und liegend (1920 × 480).
    w.set_selected_id(3);
    w.set_selected_title("Hochkant 480 x 1920".into());
    w.set_preview(pic(464, 1920, [255, 200, 60]));
    w.set_has_preview(true);
    // Verhältnis absichtlich falsch (liegend): die Höhe muss sich nach dem Bild richten.
    w.set_preview_aspect(4.0);
    grab(&win, size, &dir.join("library-preview-portrait.png"));
    w.set_preview(pic(1920, 480, [255, 80, 200]));
    w.set_preview_aspect(4.0);
    grab(&win, size, &dir.join("library-preview-wide.png"));
    // Theme gewählt: Bearbeiten, Forken, Teilen.
    w.set_selected_kind(6);
    grab(&win, size, &dir.join("library-theme.png"));
    w.set_selected_kind(5);
    w.set_pinned(true);
    settle();
    grab(&win, size, &dir.join("library-pinned.png"));
    w.set_selected_kind(0);
    w.set_has_preview(false);
    w.set_selected_id(-1);

    // Entdecken in der Vollansicht.
    let items: Vec<DcItem> = tiles
        .iter()
        .map(|t| DcItem {
            id: format!("t{}", t.id).into(),
            title: t.title.clone(),
            author: "someone".into(),
            byline: "someone".into(),
            preview: t.thumb.clone(),
            has_preview: true,
            fits: true,
            aspect: t.aspect,
            up: 3,
            down: 1,
            downloads: 128,
            favs: 17,
            screen_short: "8,8 / 9,2 Zoll".into(),
            ..Default::default()
        })
        .collect();
    let d = w.global::<Dc>();
    let mut items = items;
    if let Some(first) = items.first_mut() {
        first.album = "3 Größen".into();
    }
    d.set_items(ModelRc::new(VecModel::from(items.clone())));
    d.set_state(2);
    let variant = |label: &str, sub: &str, mine: bool| DcCat {
        key: label.into(),
        label: label.into(),
        sub: sub.into(),
        mine,
        ..Default::default()
    };
    d.set_variants(ModelRc::new(VecModel::from(vec![
        variant("1920 × 480", "Slate Hardware", true),
        variant("800 × 1280", "Slate Hardware Large", false),
        variant("480 × 800", "Slate Hardware", false),
    ])));
    let chip = |k: &str, l: &str| DcCat {
        key: k.into(),
        label: l.into(),
        ..Default::default()
    };
    d.set_chips(ModelRc::new(VecModel::from(vec![
        chip("query", "Suche: frieren"),
        chip("cat", "Anime"),
        chip("size", "4:1"),
    ])));
    d.set_pages(4);
    d.set_page(1);
    d.set_current(items[0].clone());
    d.set_has_current(true);
    d.set_selected(items[0].id.clone());
    w.set_tab(1);
    // Live-Vorschau mit einem Hinweis (Messwert ohne Wert auf diesem PC).
    d.set_live_id(items[0].id.clone());
    d.set_live_state(2);
    grab(&win, size, &dir.join("discover-tiles.png"));
    w.global::<crate::Vw>().set_right_collapsed(true);
    grab(&win, size, &dir.join("discover-collapsed.png"));
    w.global::<crate::Vw>().set_right_collapsed(false);
    d.set_live_id("".into());
    d.set_full_view(true);
    grab(&win, size, &dir.join("discover-full.png"));

    // Favoriten, Sammlung, Autorenseite, Melden, Update.
    d.set_full_view(false);
    let favs: Vec<DcItem> = items.to_vec();
    d.set_items(ModelRc::new(VecModel::from(favs.clone())));
    d.set_current(favs[0].clone());
    let cat = |k: &str, l: &str, n: i32| DcCat {
        key: k.into(),
        label: l.into(),
        count: n,
        ..Default::default()
    };
    d.set_lists(ModelRc::new(VecModel::from(vec![
        cat("c0", "Anime-Lieblinge", 5),
        cat("c1", "Büro", 1),
    ])));
    d.set_current_lists(ModelRc::new(VecModel::from(vec![
        DcCat {
            mine: true,
            ..cat("", "Anime-Lieblinge", 5)
        },
        cat("", "Büro", 1),
    ])));
    d.set_list("c0".into());
    d.set_head_kind(3);
    d.set_head_title("Anime-Lieblinge".into());
    d.set_head_sub("5 Themes · nur auf diesem PC gespeichert".into());
    d.set_head_list(0);
    grab(&win, size, &dir.join("discover-list.png"));
    d.set_list("".into());
    d.set_author("someone".into());
    d.set_head_kind(1);
    d.set_head_title("someone".into());
    d.set_head_initial("S".into());
    d.set_head_sub("7 Themes · 42 Likes".into());
    grab(&win, size, &dir.join("discover-author.png"));
    d.set_report_open(true);
    d.set_report_reason(0);
    d.set_report_text("Die Bilder sind aus einem Spiel.".into());
    grab(&win, size, &dir.join("discover-report.png"));
    d.set_report_open(false);
    w.set_update_version("0.2.0".into());
    w.set_update_notes(
        "Neu:
- Theme melden
- Favoriten und Sammlungen
- Routinen"
            .into(),
    );
    grab(&win, size, &dir.join("update-pill.png"));
    w.set_dialog(3);
    grab(&win, size, &dir.join("update-dialog.png"));
    w.set_dialog(0);
    w.set_update_version("".into());
    d.set_author("".into());
    d.set_head_kind(0);

    // Konverter: Export-Karte mit Theme-Auswahl.
    let cv = w.global::<crate::Cv>();
    cv.set_export_choices(strings(&[
        "Gerade umgewandelt: Call of the Night",
        "Neon Anime",
        "Datasheet",
    ]));
    cv.set_export_choice(0);
    cv.set_formats("TURZX (*.turtheme) · Bezel (*.bezeltheme) · turing-smart-screen, Ordner mit theme.yaml (*.yaml) · libre-panel, Ordner mit theme.json (*.json) · Display Engine (*.detheme)".into());
    w.set_tab(2);
    grab(&win, size, &dir.join("converter.png"));
    // Mit Bericht und Schriften-Liste (geladen, gewählt, gesucht, fehlt).
    cv.set_has_result(true);
    cv.set_name("TURNZX ASUS ROG FRONT BASE MOD01".into());
    cv.set_size("800 × 480".into());
    let font = |f: &str, s: &str, ok, busy| crate::CvFont {
        page: if f == "DS-Digital" {
            "https://www.dafont.com/ds-digital.font".into()
        } else {
            "".into()
        },
        family: f.into(),
        state: s.into(),
        ok,
        busy,
    };
    cv.set_fonts(ModelRc::new(VecModel::from(vec![
        font(
            "Orbitron",
            "aus dem Internet geladen und ins Theme gepackt (OFL-1.1)",
            true,
            false,
        ),
        font(
            "DS-Digital",
            "auf dafont.com (Lizenz laut dafont: Shareware) – dort laden, dann die ZIP mit „Datei wählen …“",
            false,
            false,
        ),
        font("Share Tech Mono", "wird im Internet gesucht …", false, true),
        font(
            "Square Sans Serif 7",
            "nicht im Internet gefunden – ersetzt, bitte Datei wählen",
            false,
            false,
        ),
    ])));
    cv.set_fonts_missing(true);
    grab(&win, size, &dir.join("converter-fonts.png"));
    // hochkant: Vorschau wird höher
    cv.set_preview(pic(480, 800, [120, 150, 170]));
    grab(&win, size, &dir.join("converter-portrait.png"));
    cv.set_has_result(false);
    w.set_tab(1);

    // Editor: Menüband, Leinwand, Explorer und Eigenschaften.
    let e = w.global::<Ed>();
    e.set_has_theme(true);
    e.set_name("Neon Anime".into());
    e.set_file("Neon Anime.detheme".into());
    e.set_size_text("1920 × 480".into());
    e.set_aspect(4.0);
    e.set_canvas(pic(1280, 320, [255, 80, 200]));
    let layers: Vec<EdLayer> = [
        ("CPU-Last", "Sensor", "sensor"),
        ("Uhrzeit", "Uhr", "clock"),
        ("Titel", "Text", "text"),
        ("Hintergrund", "Bild", "image"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (t, k, key))| EdLayer {
        index: (3 - i) as i32,
        title: (*t).into(),
        kind: (*k).into(),
        key: (*key).into(),
        ..Default::default()
    })
    .collect();
    e.set_layers(ModelRc::new(VecModel::from(layers)));
    e.set_sel(3);
    e.set_sel_x(0.05);
    e.set_sel_y(0.2);
    e.set_sel_w(0.3);
    e.set_sel_h(0.3);
    e.set_fields_title("CPU-Last".into());
    let f = |key: &str, label: &str, kind: i32, value: &str| EdField {
        key: key.into(),
        label: label.into(),
        kind,
        value: value.into(),
        shown: value.into(),
        swatch: slint::Color::from_rgb_u8(255, 255, 255),
        ..Default::default()
    };
    e.set_fields(ModelRc::new(VecModel::from(vec![
        f("sensor", "Sensor", 7, "CPU-Last"),
        f("x", "X", 1, "96"),
        f("y", "Y", 1, "96"),
        f("color", "Farbe", 4, "#ffffff"),
        f("visible", "Sichtbar", 2, "true"),
    ])));
    e.set_fx_fields(ModelRc::new(VecModel::from(vec![f(
        "fx_opacity",
        "Deckkraft",
        1,
        "100",
    )])));
    let asset = |name: &str, sub: &str, kind: &str, used: bool| crate::EdAsset {
        key: format!("assets/{name}").into(),
        name: name.into(),
        sub: sub.into(),
        kind: kind.into(),
        used,
    };
    e.set_assets(ModelRc::new(VecModel::from(vec![
        asset("hintergrund.png", "412 KB", "image", true),
        asset("Orbitron.ttf", "38 KB", "font", true),
        asset("alt.png", "unbenutzt", "image", false),
    ])));
    w.set_tab(4);
    grab(&win, size, &dir.join("editor.png"));

    // Datei im Ordner „Assets“ gewählt: Vorschau und Angaben
    let mut img = image::RgbaImage::new(320, 80);
    for (x, _, p) in img.enumerate_pixels_mut() {
        *p = image::Rgba([(x * 255 / 320) as u8, 40, 200, 255]);
    }
    e.set_sel(-1);
    e.set_asset_image(crate::editor::to_image(&img));
    e.set_asset_aspect(4.0);
    e.set_asset_has_image(true);
    e.set_asset_unused(false);
    let info = |l: &str, v: &str| crate::EdInfo {
        label: l.into(),
        value: v.into(),
    };
    e.set_asset_rows(ModelRc::new(VecModel::from(vec![
        info("Name", "hintergrund.png"),
        info("Art", "Bild"),
        info("Größe", "1920 × 480 px"),
        info("Dateigröße", "412 KB"),
        info("Benutzt von", "1 Ebene(n)"),
    ])));
    e.set_fields_title("hintergrund.png".into());
    e.set_asset_sel("assets/hintergrund.png".into());
    grab(&win, size, &dir.join("editor-asset.png"));

    // Sensorauswahl mit Bereichen
    let pick = |value: &str, label: &str, sub: &str, header: bool| crate::PickItem {
        value: value.into(),
        label: label.into(),
        sub: sub.into(),
        header,
    };
    e.set_picker_groups(ModelRc::new(VecModel::from(vec![
        pick("cpu", "Prozessor", "4", false),
        pick("gpu", "Grafikkarte", "6", false),
        pick("mem", "Arbeitsspeicher", "4", false),
        pick("disk", "Laufwerke", "8", false),
        pick("net", "Netzwerk", "2", false),
        pick("fan", "Lüfter", "3", false),
        pick("cores", "CPU-Kerne", "16", false),
    ])));
    e.set_picker_items(ModelRc::new(VecModel::from(vec![
        pick("", "Prozessor", "", true),
        pick("s:cpu.load", "CPU-Last", "23 %", false),
        pick("s:cpu.clock", "CPU-Takt", "4,2 GHz", false),
        pick("s:cpu.temp", "CPU-Temperatur", "54 °C", false),
        pick("", "Grafikkarte", "", true),
        pick("s:gpu.load", "GPU-Last", "8 %", false),
        pick("s:gpu.temp", "GPU-Temperatur", "41 °C", false),
        pick("s:gpu.vram.used", "VRAM belegt", "2,1 GB", false),
        pick("", "Arbeitsspeicher", "", true),
        pick("s:mem.load", "RAM-Auslastung", "47 %", false),
        pick("s:mem.used", "RAM belegt", "15,0 GB", false),
    ])));
    e.set_picker_title("Sensor wählen".into());
    e.set_picker_current("s:cpu.load".into());
    e.set_asset_sel("".into());
    e.set_sel(3);
    e.set_sel_count(1);
    e.set_picker_open(true);
    grab(&win, size, &dir.join("editor-picker.png"));
    e.set_picker_open(false);

    // Einstellungen → Sensoren mit Karte (Kacheln als Farbflächen, ohne Netz)
    w.set_tab(0);
    w.set_settings_open(true);
    let st = w.global::<crate::St>();
    st.set_page(5);
    let tiles: Vec<crate::MapTile> = (0..12)
        .map(|i| {
            let shade = if (i + i / 4) % 2 == 0 {
                [170, 211, 223, 255]
            } else {
                [242, 239, 233, 255]
            };
            let mut b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(256, 256);
            for p in b.make_mut_slice() {
                *p = slint::Rgba8Pixel {
                    r: shade[0],
                    g: shade[1],
                    b: shade[2],
                    a: shade[3],
                };
            }
            crate::MapTile {
                img: slint::Image::from_rgba8(b),
                x: (i % 4) as f32 * 256.0 - 60.0,
                y: (i / 4) as f32 * 256.0 - 100.0,
            }
        })
        .collect();
    st.set_cpu_driver_checking(true);
    st.set_cpu_driver(i18n::t("set.cpu_driver.checking").into());
    st.set_map_tiles(ModelRc::new(VecModel::from(tiles)));
    st.set_map_marker(true);
    st.set_map_mx(300.0);
    st.set_map_my(150.0);
    st.set_weather_place("Potsdam, Deutschland".into());
    grab(&win, size, &dir.join("settings-sensors.png"));
    st.set_page(0);
    grab(&win, size, &dir.join("settings-general.png"));
    st.set_page(4);
    grab(&win, size, &dir.join("settings-about.png"));
    st.set_update_state(3);
    st.set_update_found("0.2.0".into());
    grab(&win, size, &dir.join("settings-about-update.png"));
    st.set_page(2);
    grab(&win, size, &dir.join("settings-audio.png"));

    // Einstellungen → Erweitert: Profile und Routinen
    let pr = w.global::<crate::Pr>();
    pr.set_list(ModelRc::new(VecModel::from(vec![
        crate::PrItem {
            name: "Nacht".into(),
            at: "".into(),
            summary: "1 Display · 10 %".into(),
        },
        crate::PrItem {
            name: "Spiel".into(),
            at: "".into(),
            summary: "1 Display".into(),
        },
    ])));
    let ro = w.global::<crate::Ro>();
    let item = |name: &str, when: &str, profile: &str, enabled, active, broken| crate::RoItem {
        name: name.into(),
        when: when.into(),
        profile: profile.into(),
        enabled,
        active,
        broken,
    };
    ro.set_list(ModelRc::new(VecModel::from(vec![
        item(
            "Zocken",
            "Solange game.exe läuft",
            "Spiel",
            true,
            true,
            false,
        ),
        item(
            "Nachts",
            "Täglich · 22:00–07:00",
            "Nacht",
            true,
            false,
            false,
        ),
        item(
            "Wochenende",
            "Wochenende · ganztags",
            "Alt",
            false,
            false,
            true,
        ),
    ])));
    ro.set_profiles(strings(&["Nacht", "Spiel"]));
    ro.set_new_profile("Nacht".into());
    ro.set_new_days(0b001_1111);
    st.set_page(3);
    win.set_size(slint::PhysicalSize::new(size.0, 1100));
    grab(&win, (size.0, 1100), &dir.join("settings-routines.png"));
    ro.set_list(ModelRc::new(VecModel::from(Vec::<crate::RoItem>::new())));
    pr.set_list(ModelRc::new(VecModel::from(Vec::<crate::PrItem>::new())));
    grab(
        &win,
        (size.0, 1100),
        &dir.join("settings-routines-form.png"),
    );
    ro.set_new_kind(1);
    ro.set_programs(strings(&["Laufendes wählen …", "game.exe", "obs64.exe"]));
    grab(
        &win,
        (size.0, 1100),
        &dir.join("settings-routines-program.png"),
    );
    win.set_size(slint::PhysicalSize::new(size.0, size.1));

    st.set_accents(ModelRc::new(VecModel::from(vec![
        slint::Color::default(),
        slint::Color::from_rgb_u8(0x7c, 0x3a, 0xed),
        slint::Color::from_rgb_u8(0x25, 0x63, 0xeb),
        slint::Color::from_rgb_u8(0x0e, 0x8a, 0x9a),
        slint::Color::from_rgb_u8(0x16, 0xa3, 0x4a),
        slint::Color::from_rgb_u8(0x58, 0x65, 0xf2),
        slint::Color::from_rgb_u8(0xdb, 0x27, 0x77),
        slint::Color::from_rgb_u8(0xdc, 0x26, 0x26),
    ])));
    // Helles Schema (Tag)
    let pal = w.global::<crate::Pal>();
    pal.set_light(true);
    st.set_accent(0);
    settle();
    st.set_page(0);
    grab(&win, size, &dir.join("settings-general-light.png"));
    w.set_settings_open(false);
    grab(&win, size, &dir.join("library-light.png"));
    pal.set_light(false);
    pal.set_accent_pick(slint::Color::default());
    st.set_accent(0);
    settle();
    w.set_settings_open(true);
    grab(&win, size, &dir.join("settings-general.png"));
    w.set_settings_open(false);

    // Rundgang: Sprechblase unter, über und neben dem gezeigten Element
    w.set_settings_open(false);
    w.set_tab(1);
    w.global::<crate::Dc>().set_filters_open(true);
    w.global::<crate::Dc>().set_found(42);
    let orients = [
        ("", "dc.orient.all", 42),
        ("landscape", "dc.orient.landscape", 30),
        ("portrait", "dc.orient.portrait", 12),
    ];
    w.global::<crate::Dc>()
        .set_orients(slint::ModelRc::new(slint::VecModel::from(
            orients
                .map(|(k, l, n)| crate::DcCat {
                    key: k.into(),
                    label: de_ui::i18n::t(l).into(),
                    count: n,
                    ..Default::default()
                })
                .to_vec(),
        )));
    grab(&win, size, &dir.join("discover-filter.png"));
    w.global::<crate::Dc>().set_filters_open(false);
    w.set_tab(0);

    w.set_setup_open(true);
    // Das Logo gleitet herein: Zeitgeber und Übergang ablaufen lassen.
    for pause in [0, 100, 900] {
        std::thread::sleep(std::time::Duration::from_millis(pause));
        grab(&win, size, &dir.join("setup-0.png"));
    }
    for step in 0..7 {
        w.set_setup_step(step);
        grab(&win, size, &dir.join(format!("setup-{step}.png")));
    }
    w.set_setup_open(false);

    let hp = w.global::<crate::Hp>();
    hp.set_tour_open(true);
    for (name, choice) in [("tut-choice", 1), ("tut-choice-editor", 2)] {
        hp.set_tour_choice(choice);
        grab(&win, size, &dir.join(format!("{name}.png")));
    }
    hp.set_tour_choice(0);
    hp.set_tour_open(false);
    let ask = w.global::<crate::Ask>();
    let buttons: Vec<slint::SharedString> = vec![t("lib.del.yes").into(), t("lib.del.no").into()];
    ask.set_title(tf("lib.del.one", &[("0", "Neon Anime")]).into());
    ask.set_text(t("lib.del.text").into());
    ask.set_buttons(slint::ModelRc::new(slint::VecModel::from(buttons)));
    ask.set_danger(true);
    ask.set_open(true);
    grab(&win, size, &dir.join("ask-delete.png"));
    ask.set_open(false);
    hp.set_tour_open(true);
    let editor = w.global::<crate::Ed>();
    // Name, Reiter, Schritt, mit Markierung, Karte unten rechts
    for (key, tab, spot, corner) in [
        ("picker", 0, true, false),
        ("props", 0, true, false),
        ("again", 0, true, false),
        ("set_perf", 0, false, true),
        ("discover_find", 1, false, true),
        ("converter", 2, true, false),
        ("e_insert", 4, true, false),
        ("e_canvas", 4, true, false),
        ("e_props", 4, true, false),
        ("e_record", 4, true, false),
    ] {
        w.set_tab(tab);
        w.set_settings_open(key.starts_with("set_"));
        w.global::<crate::St>().set_page(1);
        editor.set_tl_open(key == "e_record");
        hp.set_tour_total(9);
        hp.set_tour_step(if key == "again" { 8 } else { 3 });
        hp.set_spot_w(0.0);
        hp.set_tour_key(key.into());
        hp.set_tour_spot(spot);
        hp.set_tour_corner(corner);
        hp.set_tour_title(i18n::t(&format!("tut.{key}.title")).into());
        hp.set_tour_text(i18n::t(&format!("tut.{key}.text")).into());
        // Erst zeichnen (dabei entstehen neue Elemente), dann laufen ihre Melde-Zeitgeber.
        grab(&win, size, &dir.join(format!("tut-{key}.png")));
        for _ in 0..4 {
            grab(&win, size, &dir.join(format!("tut-{key}.png")));
            slint::platform::update_timers_and_animations();
            settle();
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        grab(&win, size, &dir.join(format!("tut-{key}.png")));
    }
    editor.set_tl_open(false);
    w.set_tab(0);
    w.set_settings_open(false);
    hp.set_tour_open(false);
    readme_shots(&w, &win, size, &dir);
}

/// Bilder für die README mit echten Theme-Vorschauen (eigene Themes, CC BY 4.0) aus
/// `DE_README_PREVIEWS` (Ordner `previews` des Theme-Repos). Ohne die Variable: nichts.
fn readme_shots(
    w: &AppWindow,
    win: &MinimalSoftwareWindow,
    size: (u32, u32),
    dir: &std::path::Path,
) {
    let Ok(src) = std::env::var("DE_README_PREVIEWS") else {
        return;
    };
    let src = std::path::PathBuf::from(src);
    let load = |name: &str| -> Option<(slint::Image, f32)> {
        let img = image::open(src.join(format!("{name}.png")))
            .ok()?
            .to_rgba8();
        let aspect = img.width() as f32 / img.height().max(1) as f32;
        let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            img.as_raw(),
            img.width(),
            img.height(),
        );
        Some((slint::Image::from_rgba8(buf), aspect))
    };
    let names = [
        ("twin-moon-ring", "Twin Moon Ring"),
        ("studio-bonsai", "Studio Bonsai"),
        ("orbital-array", "Orbital Array"),
        ("night-drive", "Night Drive"),
        ("koi-garden", "Koi Garden"),
        ("swiss-grid", "Swiss Grid"),
        ("front-page", "Front Page"),
        ("colour-blocks", "Colour Blocks"),
        ("pale-blue-dot", "Pale Blue Dot"),
        ("monochrome-tide", "Monochrome Tide"),
    ];
    let mut tiles = Vec::new();
    let mut items = Vec::new();
    for (i, (file, title)) in names.iter().enumerate() {
        let Some((img, aspect)) = load(file) else {
            continue;
        };
        tiles.push(TileData {
            id: i as i32 + 1,
            title: (*title).into(),
            thumb: img.clone(),
            has_thumb: true,
            kind: "THEME".into(),
            fit: 0,
            on_display: i == 1,
            fav: i == 0 || i == 3,
            aspect,
            ..Default::default()
        });
        items.push(DcItem {
            id: (*file).into(),
            title: (*title).into(),
            author: "VeridonNetzwerk".into(),
            byline: "VeridonNetzwerk".into(),
            preview: img,
            has_preview: true,
            fits: true,
            aspect,
            up: 24 - i as i32,
            downloads: 240 - 20 * i as i32,
            favs: 30 - 3 * i as i32,
            screen_short: "9.2 inch".into(),
            screen: "4:1 · 1920 × 480".into(),
            category: "Minimal".into(),
            size: "240 KB".into(),
            license: "CC BY 4.0".into(),
            ..Default::default()
        });
    }
    if tiles.len() < 2 {
        return;
    }
    let pal = w.global::<crate::Pal>();
    w.set_settings_open(false);
    w.set_on_display_title("Studio Bonsai".into());
    w.set_displays(ModelRc::new(VecModel::from(vec![crate::DisplayEntry {
        key: "turzx".into(),
        label: "TURZX 9.2″".into(),
        sub: "1920 × 462".into(),
        state: 0,
    }])));
    w.set_display_index(0);
    w.set_library_count(tiles.len() as i32);
    w.set_tiles(ModelRc::new(VecModel::from(tiles.clone())));
    w.set_lib_full_view(false);
    w.set_tab(0);
    w.set_selected_id(2);
    w.set_selected_title("Studio Bonsai".into());
    w.set_selected_kind(6);
    w.set_selected_fit(0);
    w.set_preview(tiles[1].thumb.clone());
    w.set_has_preview(true);
    for (light, name) in [(true, "readme-library"), (false, "readme-library-night")] {
        pal.set_light(light);
        settle();
        grab(win, size, &dir.join(format!("{name}.png")));
    }
    pal.set_light(true);
    settle();
    let d = w.global::<Dc>();
    d.set_items(ModelRc::new(VecModel::from(items.clone())));
    d.set_chips(ModelRc::new(VecModel::from(Vec::<DcCat>::new())));
    d.set_head_kind(0);
    d.set_state(2);
    d.set_full_view(false);
    d.set_current(items[0].clone());
    d.set_has_current(true);
    d.set_selected(items[0].id.clone());
    d.set_live_id("".into());
    d.set_variants(ModelRc::new(VecModel::from(Vec::<DcCat>::new())));
    w.set_tab(1);
    settle();
    grab(win, size, &dir.join("readme-discover.png"));
    w.set_tab(4);
    // Mit DE_README_THEME (eine .detheme) zeigt der Editor ein echtes Theme.
    let mut ed = crate::editor::Editor::default();
    if let Ok(theme) = std::env::var("DE_README_THEME") {
        let theme = std::path::Path::new(&theme);
        ed.open(theme, Some(w)).expect("Theme");
        // Nur der Dateiname: der volle Pfad hat auf einem öffentlichen Bild nichts verloren.
        let name = theme.file_name().unwrap_or_default().to_string_lossy();
        w.global::<crate::Ed>().set_file(name.as_ref().into());
    }
    settle();
    grab(win, size, &dir.join("readme-editor.png"));
    w.set_tab(2);
    settle();
    grab(win, size, &dir.join("readme-converter.png"));
    w.set_tab(0);
    w.set_settings_open(true);
    let st = w.global::<crate::St>();
    st.set_fps_options(ModelRc::new(VecModel::from(vec![SharedString::from(
        "60 FPS",
    )])));
    st.set_fps_index(0);
    settle();
    grab(win, size, &dir.join("readme-settings.png"));
    w.set_settings_open(false);
}

/// Spielt den Editor mit Maus und Tastatur durch (ohne Bildschirm) und prüft, was am Theme
/// ankommt. `DE_SNAPSHOT_DIR=… cargo test -p de-ui --bin display-engine editor_input -- --ignored`
#[test]
#[ignore = "braucht DE_SNAPSHOT_DIR; nur von Hand"]
fn editor_input() {
    use crate::editor::probe;
    use slint::platform::{Key, PointerEventButton as Btn, WindowEvent as Ev};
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
    crate::scene::apply(&w);
    w.global::<T>()
        .on_tr(|key, _| SharedString::from(i18n::t(key.as_str())));
    crate::editor::wire(&w);
    w.show().expect("zeigen");
    w.set_tab(4);
    let mut ed = crate::editor::Editor::default();
    ed.new_blank(1920, 480, "", Some(&w));
    probe::start(ed, w.clone_strong());
    probe::with(|e, w| {
        e.field("canvas_bg", "#ff00ff", true, w);
        e.add("rect", w);
        e.field("x", "300", true, w);
        e.field("y", "120", true, w);
        e.field("w", "300", true, w);
        e.field("h", "200", true, w);
        e.field("color", "#00ff00", true, w);
        e.push_all(w);
    });

    // Lage der Leinwand im Fenster: an der Hintergrundfarbe erkennen.
    let canvas = |name: &str| -> (f32, f32, f32, f32) {
        settle();
        grab(&win, size, &dir.join(name));
        let img = image::open(dir.join(name)).expect("Bild").to_rgb8();
        let (mut x0, mut y0, mut x1, mut y1) = (size.0, size.1, 0, 0);
        for (x, y, p) in img.enumerate_pixels() {
            // nur die Arbeitsfläche: rechts daneben gibt es Farbfelder derselben Farbe
            if x < 1030 && p.0[0] > 245 && p.0[1] < 10 && p.0[2] > 245 {
                (x0, y0) = (x0.min(x), y0.min(y));
                (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
            }
        }
        (x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32)
    };
    let pos = |x: f32, y: f32| slint::LogicalPosition::new(x, y);
    let send = |e: Ev| {
        win.window().dispatch_event(e);
        slint::platform::update_timers_and_animations();
    };
    let down = |x: f32, y: f32, button: Btn| {
        send(Ev::PointerMoved {
            position: pos(x, y),
        });
        send(Ev::PointerPressed {
            position: pos(x, y),
            button,
        });
    };
    let up = |x: f32, y: f32, button: Btn| {
        send(Ev::PointerReleased {
            position: pos(x, y),
            button,
        });
    };
    let drag = |from: (f32, f32), to: (f32, f32), button: Btn| {
        down(from.0, from.1, button);
        for k in 1..=4 {
            let t = k as f32 / 4.0;
            send(Ev::PointerMoved {
                position: pos(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t),
            });
        }
        up(to.0, to.1, button);
    };
    let key = |k: slint::SharedString, ctrl: bool| {
        let c: slint::SharedString = Key::Control.into();
        if ctrl {
            send(Ev::KeyPressed { text: c.clone() });
        }
        send(Ev::KeyPressed { text: k.clone() });
        send(Ev::KeyReleased { text: k });
        if ctrl {
            send(Ev::KeyReleased { text: c });
        }
    };
    let layers = || {
        probe::with(|e, _| {
            let t = &e.package().expect("Theme").theme;
            t.layers
                .iter()
                .map(|l| {
                    let r = de_theme::edit::rect_of(l);
                    (
                        (r.x * 1920.0).round() as i32,
                        (r.y * 480.0).round() as i32,
                        (r.w * 1920.0).round() as i32,
                        (r.h * 480.0).round() as i32,
                        l.fx.rotate.round() as i32,
                        l.fx.name.clone(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .expect("Editor")
    };

    let (ox, oy, dw, _) = canvas("input-1.png");
    assert!(dw > 500.0, "Leinwand nicht gefunden");
    let k = dw / 1920.0;
    let at = |x: f32, y: f32| (ox + x * k, oy + y * k);

    // Anklicken wählt, Ziehen verschiebt.
    drag(at(450.0, 220.0), at(550.0, 260.0), Btn::Left);
    let l = layers();
    assert!(
        (l[0].0 - 400).abs() <= 3 && (l[0].1 - 160).abs() <= 3,
        "{l:?}"
    );
    // Rechte Kante ziehen
    drag(at(700.0, 260.0), at(800.0, 300.0), Btn::Left);
    let l = layers();
    assert!((l[0].2 - 400).abs() <= 6 && l[0].3 == 200, "{l:?}");
    // Linke obere Ecke: die rechte untere bleibt stehen
    let before = (l[0].0 + l[0].2, l[0].1 + l[0].3);
    drag(
        at(l[0].0 as f32, l[0].1 as f32),
        at(l[0].0 as f32 - 60.0, l[0].1 as f32 - 40.0),
        Btn::Left,
    );
    let l = layers();
    assert!(
        (l[0].0 + l[0].2 - before.0).abs() <= 2 && (l[0].1 + l[0].3 - before.1).abs() <= 2,
        "{l:?}"
    );
    assert!(l[0].2 > 440 && l[0].3 > 230, "{l:?}");
    canvas("input-2.png");
    // Drehgriff: nach rechts ziehen = 90°
    let c = at((l[0].0 + l[0].2 / 2) as f32, (l[0].1 + l[0].3 / 2) as f32);
    let top = at((l[0].0 + l[0].2 / 2) as f32, l[0].1 as f32);
    drag((top.0, top.1 - 20.0), (c.0 + 150.0, c.1), Btn::Left);
    assert_eq!(layers()[0].4, 90, "{:?}", layers());
    key("z".into(), true);
    assert_eq!(layers()[0].4, 0, "Rückgängig nach dem Drehen");

    // Zwischenablage, alles wählen, löschen, zurück
    key("c".into(), true);
    key("v".into(), true);
    assert_eq!(layers().len(), 2);
    key("a".into(), true);
    assert_eq!(w.global::<Ed>().get_sel_count(), 2);
    canvas("input-3.png");
    key(Key::Delete.into(), false);
    assert_eq!(layers().len(), 0);
    key("z".into(), true);
    assert_eq!(layers().len(), 2);
    // Pfeiltasten
    key("a".into(), true);
    let was = layers();
    key(Key::RightArrow.into(), false);
    assert_eq!(layers()[0].0, was[0].0 + 1);
    // Auswahlrahmen über alles
    key(Key::Escape.into(), false);
    assert_eq!(w.global::<Ed>().get_sel_count(), 0);
    drag(at(20.0, 5.0), at(1900.0, 475.0), Btn::Left);
    assert_eq!(w.global::<Ed>().get_sel_count(), 2, "Auswahlrahmen");

    // Mausrad zoomt, mittlere Taste verschiebt, F passt wieder ein
    key(Key::Escape.into(), false);
    let m = at(960.0, 240.0);
    send(Ev::PointerMoved {
        position: pos(m.0, m.1),
    });
    send(Ev::PointerScrolled {
        position: pos(m.0, m.1),
        delta_x: 0.0,
        delta_y: 60.0,
    });
    let zoomed = canvas("input-4.png");
    assert!(zoomed.2 > dw, "Zoom: {zoomed:?}");
    drag(m, (m.0, m.1 + 80.0), Btn::Middle);
    let panned = canvas("input-5.png");
    assert!(
        (panned.1 - zoomed.1 - 80.0).abs() < 3.0,
        "Verschieben: {zoomed:?} {panned:?}"
    );
    key("f".into(), false);
    let fit = canvas("input-6.png");
    assert!(
        (fit.2 - dw).abs() < 2.0 && (fit.1 - oy).abs() < 2.0,
        "Einpassen: {fit:?}"
    );

    // Rechtsklick: Menü
    let r = layers()[1].clone();
    let p = at((r.0 + r.2 - 20) as f32, (r.1 + r.3 - 20) as f32);
    down(p.0, p.1, Btn::Right);
    up(p.0, p.1, Btn::Right);
    canvas("input-menu.png");
    key(Key::Escape.into(), false);

    // Farbwähler öffnen, im Feld klicken: die Farbe der Ebene ändert sich.
    probe::with(|e, w| {
        e.new_blank(1920, 480, "", Some(w));
        e.add("rect", w);
        e.color_open("color", "#6d5bff", w);
    });
    settle();
    grab(&win, size, &dir.join("color-picker.png"));
    probe::with(|e, w| {
        let g = w.global::<Ed>();
        g.set_cp_h(0.0);
        g.set_cp_s(1.0);
        g.set_cp_v(1.0);
        e.color_move(w);
        let l = &e.package().expect("Theme").theme.layers[0];
        let f = de_theme::edit::layer_fields(l, &e.package().unwrap().theme.canvas, &[]);
        assert!(f.iter().any(|f| f.key == "color" && f.value == "#ff0000"));
        e.scrub_start("x", "100");
        e.scrub_to(25.0, w);
    });
    assert_eq!(layers()[0].0, 125, "Zahl ziehen");
    w.global::<Ed>().set_cp_open(false);

    // Echte Themes öffnen (z. B. aus dem Theme-Studio) und die größte Textebene wählen.
    if let Ok(files) = std::env::var("DE_EDITOR_THEMES") {
        for (n, file) in files.split(';').enumerate() {
            probe::with(|e, w| {
                e.open(std::path::Path::new(file), Some(w)).expect("öffnen");
                let count = e.package().expect("Theme").theme.layers.len();
                e.select(count as i32 - 1, w);
                e.push_all(w);
            });
            settle();
            grab(&win, size, &dir.join(format!("studio-{n}.png")));
        }
    }

    // Zeitleiste und 3D: Objekt einfügen, zu Sekunde 2 gehen, mit der Maus verschieben.
    probe::with(|e, w| {
        e.new_blank(1920, 480, "", Some(w));
        e.field("canvas_bg", "#ff00ff", true, w);
        e.add("model", w);
        e.field("color", "#00ff00", true, w);
        e.field("spin", "0", true, w);
        e.push_all(w);
    });
    let (ox, oy, cw, ch) = canvas("tl-0.png");
    probe::with(|e, w| e.tl_toggle(w));
    settle();
    let (ox2, oy2, cw2, ch2) = canvas("tl-open.png");
    let _ = (ox, oy, cw, ch);
    probe::with(|e, w| e.tl_seek(2.0, w));
    let mid = (ox2 + cw2 / 2.0, oy2 + ch2 / 2.0);
    drag(mid, (mid.0 + cw2 / 4.0, mid.1), Btn::Left);
    let layer = || {
        let mut l = None;
        probe::with(|e, _| l = Some(e.package().expect("Theme").theme.layers[0].clone()));
        l.expect("Ebene")
    };
    let l = layer();
    assert_eq!(l.fx.keys.len(), 2, "Anfang und Ziel: {:?}", l.fx.keys);
    assert!((l.fx.keys[1].x - 0.25).abs() < 0.02, "{:?}", l.fx.keys[1]);
    let base = de_theme::edit::rect_of(&l);
    assert!(
        (base.x + base.w / 2.0 - 0.5).abs() < 0.01,
        "Grundlage bleibt"
    );
    // Zu einer dritten Zeit drehen; die Grundlage bleibt, ein Schlüsselbild kommt dazu.
    probe::with(|e, w| {
        e.tl_seek(3.0, w);
        e.posed(w, |e, w| e.field("ry", "210", true, w));
    });
    let l = layer();
    assert_eq!(l.fx.keys.len(), 3, "{:?}", l.fx.keys);
    assert!((l.fx.keys[2].ry - 180.0).abs() < 1.0, "{:?}", l.fx.keys[2]);
    // Rückgängig nimmt genau das letzte Schlüsselbild zurück.
    probe::with(|e, w| e.undo(false, w));
    assert_eq!(layer().fx.keys.len(), 2);
    probe::with(|e, w| {
        e.undo(true, w);
        e.tl_seek(1.0, w);
    });
    settle();
    grab(&win, size, &dir.join("timeline.png"));
    probe::with(|e, w| {
        e.tl_move_key(0, 2.0, 2.5, w);
        e.tl_ease(w);
    });
    assert_eq!(layer().fx.keys[1].t, 2.5);
    probe::with(|e, _| {
        e.package()
            .expect("Theme")
            .validate()
            .expect("mit Schlüsselbildern gültig");
    });
    // Alle fertigen Formen nebeneinander.
    probe::with(|e, w| {
        e.tl_toggle(w);
        e.new_blank(1920, 480, "", Some(w));
        for (i, shape) in de_theme::mesh::SHAPES.iter().enumerate() {
            e.add("model", w);
            e.field("shape", shape, true, w);
            e.field("x", &format!("{}", 30 + 310 * i), true, w);
            e.field("y", "90", true, w);
            e.field("w", "300", true, w);
            e.field("h", "300", true, w);
        }
        e.select(-1, w);
    });
    settle();
    grab(&win, size, &dir.join("shapes.png"));

    // Die übrigen Reiter der Werkzeugleiste und das kleinste Fenster.
    for (name, x) in [("einfuegen", 96.0), ("anordnen", 167.0), ("ansicht", 232.0)] {
        for ev in [
            Ev::PointerPressed {
                position: slint::LogicalPosition::new(x, 68.0),
                button: Btn::Left,
            },
            Ev::PointerReleased {
                position: slint::LogicalPosition::new(x, 68.0),
                button: Btn::Left,
            },
        ] {
            win.dispatch_event(ev);
        }
        settle();
        grab(&win, size, &dir.join(format!("ribbon-{name}.png")));
    }
    win.set_size(slint::PhysicalSize::new(1040, 660));
    settle();
    for page in [0, 1, 2, 4] {
        w.set_tab(page);
        settle();
        grab(&win, (1040, 660), &dir.join(format!("small-{page}.png")));
    }
    w.set_tab(4);
    win.set_size(slint::PhysicalSize::new(size.0, size.1));
    settle();

    // Bausteine auf breiter und hoher Leinwand (zum Ansehen)
    for (name, size_) in [("wide", (1920, 480)), ("tall", (480, 1920))] {
        for kind in ["split_clock", "stacked_clock", "date_block", "music"] {
            probe::with(|e, w| {
                e.new_blank(size_.0, size_.1, "", Some(w));
                e.add(kind, w);
                e.push_all(w);
            });
            settle();
            grab(&win, size, &dir.join(format!("preset-{name}-{kind}.png")));
        }
    }

    probe::stop();
}
