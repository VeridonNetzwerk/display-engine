// SPDX-License-Identifier: GPL-3.0-or-later
//! Ebenen-Einstellungen (Animation, Deckkraft, Verknüpfungen) und eigene Eigenschaften.

use de_sensors::Readings;
use de_theme::edit;
use de_theme::model::{Anim, PropKind};
use de_theme::{Package, Renderer};
use std::collections::HashMap;

fn pkg_with_rect() -> Package {
    let mut p = Package {
        theme: edit::blank(100, 50, "Test"),
        assets: std::collections::BTreeMap::new(),
    };
    let mut l = edit::new_layer("rect", &p.theme.canvas).unwrap();
    if let de_theme::Layer::Rect { rect, color, .. } = &mut l {
        *rect = de_theme::model::Rect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        *color = "#ff0000".into();
    }
    p.theme.canvas.background = "#000000".into();
    p.theme.layers.push(l.into());
    p
}

fn pixel(r: &mut Renderer) -> [u8; 4] {
    r.redraw(&Readings::new(), &de_theme::clock::now())
        .get_pixel(50, 25)
        .0
}

#[test]
fn old_themes_without_fx_still_load_and_roundtrip() {
    let p = pkg_with_rect();
    let json = serde_json::to_string(&p.theme).unwrap();
    assert!(
        !json.contains("\"fx\""),
        "Standardwerte werden nicht gespeichert"
    );
    let back: de_theme::Theme = serde_json::from_str(&json).unwrap();
    assert_eq!(back, p.theme);
}

#[test]
fn fx_fields_set_and_roundtrip() {
    let mut p = pkg_with_rect();
    edit::set_field(&mut p.theme, Some(0), "fx_anim", "pulse").unwrap();
    edit::set_field(&mut p.theme, Some(0), "fx_opacity", "50").unwrap();
    edit::set_field(&mut p.theme, Some(0), "fx_name", "Hintergrund").unwrap();
    assert_eq!(p.theme.layers[0].fx.anim, Anim::Pulse);
    assert!((p.theme.layers[0].fx.opacity - 0.5).abs() < 1e-6);
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "fx_anim", "wackeln"),
        Err(edit::FieldError::Choice)
    );
    let keys: Vec<&str> = edit::fx_fields(&p.theme.layers[0], &p.theme.properties, &p.theme.canvas)
        .iter()
        .map(|f| f.key)
        .collect();
    assert!(keys.contains(&"fx_period") && keys.contains(&"fx_amount"));
    assert!(
        keys.contains(&"fx_show_if"),
        "Musik und Mikrofon stehen immer zur Wahl"
    );
    assert!(
        !keys.contains(&"fx_text_from"),
        "ohne Eigenschaften keine Verknüpfung"
    );
    let json = serde_json::to_string(&p.theme).unwrap();
    let back: de_theme::Theme = serde_json::from_str(&json).unwrap();
    assert_eq!(back, p.theme);
}

#[test]
fn opacity_and_hidden_change_the_picture() {
    let mut p = pkg_with_rect();
    p.theme.layers[0].fx.opacity = 0.5;
    let mut r = Renderer::new(p.clone(), true);
    let px = pixel(&mut r);
    assert!(
        px[0] > 100 && px[0] < 160,
        "halb deckend über Schwarz: {px:?}"
    );
    p.theme.layers[0].fx.opacity = 1.0;
    p.theme.layers[0].fx.hidden = true;
    let mut r = Renderer::new(p, true);
    assert_eq!(pixel(&mut r)[0], 0);
}

#[test]
fn toggle_and_color_properties_drive_layers() {
    let mut p = pkg_with_rect();
    let t = edit::add_prop(&mut p.theme, "toggle", "Rechteck zeigen").unwrap();
    let c = edit::add_prop(&mut p.theme, "color", "Farbe").unwrap();
    let (tid, cid) = (
        p.theme.properties[t].id.clone(),
        p.theme.properties[c].id.clone(),
    );
    edit::set_field(&mut p.theme, Some(0), "fx_show_if", &tid).unwrap();
    edit::set_field(&mut p.theme, Some(0), "fx_color_from", &cid).unwrap();
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "fx_show_if", &cid),
        Err(edit::FieldError::Choice),
        "Farbe ist keine Ja/Nein-Eigenschaft"
    );
    let mut r = Renderer::new(p.clone(), true);
    // Standard: an, Farbe #5865f2
    assert_eq!(pixel(&mut r), [0x58, 0x65, 0xf2, 255]);
    r.set_prop_values(HashMap::from([
        (cid.clone(), "#00ff00".to_string()),
        (tid.clone(), "true".to_string()),
    ]));
    assert_eq!(pixel(&mut r), [0, 255, 0, 255]);
    r.set_prop_values(HashMap::from([(tid.clone(), "false".to_string())]));
    assert_eq!(pixel(&mut r)[..3], [0, 0, 0]);
    // Entfernen löst die Verknüpfung
    edit::remove_prop(&mut p.theme, t);
    assert!(p.theme.layers[0].fx.show_if.is_empty());
}

#[test]
fn slider_property_limits() {
    let mut p = pkg_with_rect();
    let s = edit::add_prop(&mut p.theme, "slider", "Stärke").unwrap();
    edit::set_prop(&mut p.theme, s, "max", "10").unwrap();
    assert!(matches!(
        p.theme.properties[s].kind,
        PropKind::Slider { max, value, .. } if max == 10.0 && value == 10.0
    ));
    assert_eq!(
        edit::set_prop(&mut p.theme, s, "value", "11"),
        Err(edit::FieldError::Range)
    );
    assert!(edit::valid_prop_value(&p.theme.properties[s], "5"));
    assert!(!edit::valid_prop_value(&p.theme.properties[s], "50"));
}

#[test]
fn animated_theme_redraws_fast() {
    let mut p = pkg_with_rect();
    let r = Renderer::new(p.clone(), true);
    assert_eq!(r.refresh_ms(), 1000);
    p.theme.layers[0].fx.anim = Anim::ScrollLeft;
    let mut r = Renderer::new(p, true);
    assert_eq!(r.refresh_ms(), de_theme::render::ANIM_MS);
    // Laufschrift: nach einem halben Durchlauf ist die Fläche verschoben, aber lückenlos.
    r.set_anim_time(1.0);
    assert_eq!(pixel(&mut r)[..3], [255, 0, 0]);
}

#[test]
fn hidden_animation_does_not_force_fast_redraw() {
    let mut p = pkg_with_rect();
    p.theme.layers[0].fx.anim = Anim::ScrollLeft;
    p.theme.layers[0].fx.hidden = true;
    let r = Renderer::new(p, true);
    assert_eq!(r.refresh_ms(), 1000, "versteckte Ebenen kosten nichts");
}

#[test]
fn validation_rejects_broken_links_and_duplicate_ids() {
    let mut p = pkg_with_rect();
    assert!(p.validate().is_ok());
    p.theme.layers[0].fx.show_if = "fehlt".into();
    assert!(matches!(
        p.validate(),
        Err(de_theme::ThemeError::Layer { layer: 1, .. })
    ));
    p.theme.layers[0].fx.show_if.clear();
    edit::add_prop(&mut p.theme, "toggle", "A").unwrap();
    edit::add_prop(&mut p.theme, "toggle", "B").unwrap();
    assert!(p.validate().is_ok());
    p.theme.properties[1].id = p.theme.properties[0].id.clone();
    assert!(matches!(
        p.validate(),
        Err(de_theme::ThemeError::Property { .. })
    ));
}

#[test]
fn video_layer_draws_frame_or_poster_and_validates() {
    let mut p = pkg_with_rect();
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(4, 2, image::Rgba([0, 0, 255, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let i = edit::add_video(&mut p, "clip.mp4", vec![1, 2, 3], Some(("poster.png", png))).unwrap();
    assert!(p.validate().is_ok());
    let json = serde_json::to_string(&p.theme).unwrap();
    let back: de_theme::Theme = serde_json::from_str(&json).unwrap();
    assert_eq!(back, p.theme);
    let mut r = Renderer::new(p.clone(), true);
    assert!(r.animated(), "Video-Themes werden laufend neu gezeichnet");
    assert_eq!(r.videos(), vec![(i, "assets/clip.mp4".to_string())]);
    // ohne Videobild: Standbild
    assert_eq!(pixel(&mut r), [0, 0, 255, 255]);
    r.set_video_frame(
        i,
        image::RgbaImage::from_pixel(8, 4, image::Rgba([0, 255, 0, 255])),
    );
    assert_eq!(pixel(&mut r), [0, 255, 0, 255]);
    // Video, das nicht im Theme liegt, ist ein Fehler
    if let de_theme::Layer::Video { src, .. } = &mut *p.theme.layers[i] {
        *src = "assets/fehlt.mp4".into();
    }
    assert!(p.validate().is_err());
    assert!(edit::add_video(&mut p, "bild.png", vec![1], None).is_err());
}

#[test]
fn made_for_display_is_stored() {
    let mut p = pkg_with_rect();
    edit::set_field(&mut p.theme, None, "display", "turzx-9.2-usb").unwrap();
    assert_eq!(p.theme.meta.display, "turzx-9.2-usb");
    assert!(edit::set_field(&mut p.theme, None, "display", "a b").is_err());
    edit::set_field(&mut p.theme, None, "display", edit::NO_LINK).unwrap();
    assert!(p.theme.meta.display.is_empty());
}

#[test]
fn video_crop_shows_only_the_cut_out() {
    let mut p = pkg_with_rect();
    let i = edit::add_video(&mut p, "clip.mp4", vec![1, 2, 3], None).unwrap();
    // Ausschnitt: rechte Hälfte des Videos
    if let de_theme::Layer::Video { crop, .. } = &mut *p.theme.layers[i] {
        *crop = Some(de_theme::model::Rect {
            x: 0.5,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        });
    }
    assert!(p.validate().is_ok());
    let mut r = Renderer::new(p.clone(), true);
    // links rot, rechts grün: mit Ausschnitt ist auch die Mitte grün
    let mut f = image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 255]));
    for y in 0..4 {
        for x in 4..8 {
            f.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
        }
    }
    r.set_video_frame(i, f);
    assert_eq!(
        r.redraw(&Readings::new(), &de_theme::clock::now())
            .get_pixel(10, 25)
            .0,
        [0, 255, 0, 255]
    );
    // Ausschnitt außerhalb des Videos ist ein Fehler
    if let de_theme::Layer::Video { crop, .. } = &mut *p.theme.layers[i] {
        *crop = Some(de_theme::model::Rect {
            x: 0.8,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        });
    }
    assert!(p.validate().is_err());
}

/// Text wird zwischengespeichert: gleiches Bild beim zweiten Mal, neues Bild nach einer
/// Änderung des Textes.
#[test]
fn cached_text_matches_and_follows_changes() {
    let mut p = pkg_with_rect();
    let l = edit::new_layer("text", &p.theme.canvas).unwrap();
    p.theme.layers.push(l.into());
    let t = de_theme::clock::now();
    let mut fresh = Renderer::new(p.clone(), true);
    let first = fresh.redraw(&Readings::new(), &t);
    let mut r = Renderer::new(p.clone(), true);
    let _ = r.redraw(&Readings::new(), &t);
    let again = r.redraw(&Readings::new(), &t);
    assert_eq!(first, again);
    assert!(
        r.text_box(1).is_some(),
        "Textkasten auch aus dem Zwischenspeicher"
    );
    let i = r.package().theme.layers.len() - 1;
    edit::set_field(&mut r.package_mut().theme, Some(i), "text", "Ganz anders").unwrap();
    let changed = r.redraw(&Readings::new(), &t);
    assert_ne!(again, changed);
}
