// SPDX-License-Identifier: GPL-3.0-or-later

use de_theme::Package;
use de_theme::edit::{self, FieldError, FieldKind, History, LAYER_KINDS};
use de_theme::model::{Layer, Rect};
use std::collections::BTreeMap;

fn pkg() -> Package {
    Package {
        theme: edit::blank(1920, 462, "Test"),
        assets: BTreeMap::new(),
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(w, h, image::Rgba([1, 2, 3, 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

#[test]
fn every_new_layer_is_valid_and_on_canvas() {
    let mut p = pkg();
    for k in LAYER_KINDS {
        if k == "image" || k == "video" {
            assert!(edit::new_layer(k, &p.theme.canvas).is_none());
            continue;
        }
        let l = edit::new_layer(k, &p.theme.canvas).expect(k);
        assert_eq!(edit::kind_of(&l), k);
        let r = edit::rect_of(&l);
        assert!(
            r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1.0 && r.y + r.h <= 1.0,
            "{k}: {r:?}"
        );
        p.theme.layers.push(l.into());
    }
    edit::add_image(&mut p, "Foto.png", png(400, 200)).unwrap();
    p.validate().expect("alle neuen Ebenen gültig");
    // Bild behält sein Seitenverhältnis (in Pixeln).
    let r = edit::rect_of(p.theme.layers.last().unwrap());
    let ratio = (r.w * 1920.0) / (r.h * 462.0);
    assert!((ratio - 2.0).abs() < 0.01, "{ratio}");
}

#[test]
fn fields_show_pixels_and_write_back_fractions() {
    let mut p = pkg();
    p.theme.layers.push(
        (Layer::Rect {
            rect: Rect {
                x: 0.25,
                y: 0.5,
                w: 0.5,
                h: 0.25,
            },
            color: "#112233".into(),
            radius: 0.0,
        })
        .into(),
    );
    let f = edit::layer_fields(&p.theme.layers[0], &p.theme.canvas, &[]);
    let get = |k: &str| f.iter().find(|x| x.key == k).unwrap().value.clone();
    assert_eq!(get("x"), "480");
    assert_eq!(get("y"), "231");
    assert_eq!(get("w"), "960");
    assert_eq!(get("color"), "#112233");

    edit::set_field(&mut p.theme, Some(0), "x", "960").unwrap();
    edit::set_field(&mut p.theme, Some(0), "h", "46,2").unwrap();
    let r = edit::rect_of(&p.theme.layers[0]);
    assert_eq!(r.x, 0.5);
    assert!((r.h - 0.1).abs() < 1e-6);
    // Farbe ohne # wird angenommen und klein geschrieben.
    edit::set_field(&mut p.theme, Some(0), "color", "FFAA00").unwrap();
    assert!(matches!(&*p.theme.layers[0], Layer::Rect { color, .. } if color == "#ffaa00"));
}

#[test]
fn bad_input_changes_nothing() {
    let mut p = pkg();
    p.theme
        .layers
        .push(edit::new_layer("bar", &p.theme.canvas).unwrap().into());
    let before = p.theme.clone();
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "x", "abc"),
        Err(FieldError::Number)
    );
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "color", "rot"),
        Err(FieldError::Color)
    );
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "max", "-5"),
        Err(FieldError::Range),
        "max nicht unter min"
    );
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "sensor", "cpu.lsat"),
        Err(FieldError::Choice)
    );
    assert_eq!(
        edit::set_field(&mut p.theme, Some(0), "text", "x"),
        Err(FieldError::Unknown),
        "Balken hat keinen Text"
    );
    assert_eq!(
        edit::set_field(&mut p.theme, None, "width", "99999"),
        Err(FieldError::Range)
    );
    assert_eq!(p.theme, before);
}

#[test]
fn every_field_round_trips() {
    let mut p = pkg();
    for k in LAYER_KINDS
        .iter()
        .filter(|k| **k != "image" && **k != "video")
    {
        p.theme
            .layers
            .push(edit::new_layer(k, &p.theme.canvas).unwrap().into());
    }
    let sensors = vec!["cpu.load".to_string(), "gpu.temp".to_string()];
    for i in 0..p.theme.layers.len() {
        let fields = edit::layer_fields(&p.theme.layers[i], &p.theme.canvas, &sensors);
        for f in fields {
            // Den angezeigten Wert wieder einsetzen: muss gehen und nichts verschieben.
            let before = p.theme.clone();
            edit::set_field(&mut p.theme, Some(i), f.key, &f.value)
                .unwrap_or_else(|e| panic!("{} {}: {e:?}", i, f.key));
            let again = edit::layer_fields(&p.theme.layers[i], &p.theme.canvas, &sensors);
            let v = &again.iter().find(|x| x.key == f.key).unwrap().value;
            assert_eq!(v, &f.value, "Ebene {i}, Feld {}", f.key);
            if f.kind == FieldKind::Choice {
                assert!(f.options.contains(&f.value), "{}: {:?}", f.key, f.options);
            }
            let _ = before;
        }
    }
    for f in edit::canvas_fields(&p.theme) {
        edit::set_field(&mut p.theme, None, f.key, &f.value).unwrap();
    }
    p.validate().unwrap();
}

#[test]
fn hit_test_finds_topmost() {
    let mut p = pkg();
    let full = Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    let small = Rect {
        x: 0.4,
        y: 0.4,
        w: 0.2,
        h: 0.2,
    };
    for r in [full, small] {
        p.theme.layers.push(
            (Layer::Rect {
                rect: r,
                color: "#000000".into(),
                radius: 0.0,
            })
            .into(),
        );
    }
    assert_eq!(edit::layer_at(&p.theme, 0.5, 0.5), Some(1));
    assert_eq!(edit::layer_at(&p.theme, 0.1, 0.1), Some(0));
    assert_eq!(edit::layer_at(&p.theme, 1.5, 0.1), None);
}

#[test]
fn moving_snaps_and_stays_reachable() {
    let c = edit::blank(1000, 500, "x").canvas;
    let base = Rect {
        x: 0.1,
        y: 0.1,
        w: 0.2,
        h: 0.2,
    };
    // 5 px vor dem linken Rand → rastet auf 0 ein.
    let r = edit::moved(base, -0.095, 0.0, &c, true);
    assert_eq!(r.x, 0.0);
    // Ohne Einrasten bleibt es bei 5 px.
    let r = edit::moved(base, -0.095, 0.0, &c, false);
    assert!((r.x * 1000.0 - 5.0).abs() < 0.01);
    // Mitte: Ebene 200 px breit, Mitte bei 503 px → rastet auf 500 ein.
    let r = edit::moved(base, 0.303, 0.0, &c, true);
    assert!(
        (r.x * 1000.0 + 100.0 - 500.0).abs() < 0.01,
        "{}",
        r.x * 1000.0
    );
    // Weit hinaus geschoben: ein Stück bleibt sichtbar.
    let r = edit::moved(base, 5.0, 5.0, &c, true);
    assert!(r.x < 1.0 && r.y < 1.0);
    let r = edit::moved(base, -5.0, -5.0, &c, true);
    assert!(r.x + r.w > 0.0 && r.y + r.h > 0.0);
    // Größe: nie kleiner als 4 px, rechte Kante rastet am Rand ein.
    let r = edit::resized(base, -1.0, -1.0, &c, true);
    assert!((r.w * 1000.0 - 4.0).abs() < 0.01 && (r.h * 500.0 - 4.0).abs() < 0.01);
    let r = edit::resized(base, 0.695, 0.0, &c, true);
    assert!((r.x + r.w - 1.0).abs() < 1e-6, "{}", r.x + r.w);
}

#[test]
fn reorder_and_duplicate() {
    let mut p = pkg();
    for k in ["rect", "text", "clock"] {
        p.theme
            .layers
            .push(edit::new_layer(k, &p.theme.canvas).unwrap().into());
    }
    assert_eq!(edit::reorder(&mut p.theme, 0, true), 1);
    assert_eq!(edit::kind_of(&p.theme.layers[1]), "rect");
    assert_eq!(edit::reorder(&mut p.theme, 2, true), 2, "oben bleibt oben");
    assert_eq!(
        edit::reorder(&mut p.theme, 0, false),
        0,
        "unten bleibt unten"
    );
    let n = edit::duplicate(&mut p.theme, 1).unwrap();
    assert_eq!(n, 2);
    assert_eq!(p.theme.layers.len(), 4);
    assert_eq!(
        edit::kind_of(&p.theme.layers[2]),
        edit::kind_of(&p.theme.layers[1])
    );
    assert_ne!(
        edit::rect_of(&p.theme.layers[2]),
        edit::rect_of(&p.theme.layers[1]),
        "Kopie versetzt"
    );
}

#[test]
fn undo_groups_typing_in_one_field() {
    let mut p = pkg();
    let mut h = History::default();
    p.theme
        .layers
        .push(edit::new_layer("text", &p.theme.canvas).unwrap().into());
    let start = p.theme.clone();
    for t in ["H", "Ha", "Hal", "Hallo"] {
        h.record(&p.theme, Some(0), Some("text"));
        edit::set_field(&mut p.theme, Some(0), "text", t).unwrap();
    }
    h.record(&p.theme, Some(0), Some("x"));
    edit::set_field(&mut p.theme, Some(0), "x", "10").unwrap();
    let done = p.theme.clone();
    assert!(h.undo(&mut p.theme), "x zurück");
    assert!(h.undo(&mut p.theme), "ganzer Text zurück");
    assert_eq!(p.theme, start);
    assert!(!h.undo(&mut p.theme));
    assert!(h.redo(&mut p.theme));
    assert!(h.redo(&mut p.theme));
    assert_eq!(p.theme, done);
    assert!(!h.can_redo());
}

#[test]
fn assets_get_safe_unique_names_and_unused_are_dropped() {
    let mut p = pkg();
    let a = edit::import_asset(&mut p, "../../böse name?.png", png(2, 2)).unwrap();
    assert!(de_theme::package::safe_name(&a), "{a}");
    assert!(!a.contains(".."));
    let same = edit::import_asset(&mut p, "../../böse name?.png", png(2, 2)).unwrap();
    assert_eq!(a, same, "gleiche Datei nicht doppelt");
    let other = edit::import_asset(&mut p, "../../böse name?.png", png(3, 3)).unwrap();
    assert_ne!(a, other);
    assert_eq!(p.assets.len(), 2);
    let i = edit::add_image(&mut p, "bild.png", png(10, 10)).unwrap();
    edit::prune_assets(&mut p);
    assert_eq!(p.assets.len(), 1, "nur das benutzte Bild bleibt");
    assert!(matches!(&*p.theme.layers[i], Layer::Image { src, .. } if p.assets.contains_key(src)));
    p.validate().unwrap();
}

#[test]
fn saved_theme_with_preview_loads_back() {
    let d = std::env::temp_dir().join(format!("de-edit-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join("neu.detheme");
    let mut p = pkg();
    p.theme
        .layers
        .push(edit::new_layer("clock", &p.theme.canvas).unwrap().into());
    p.save_with_preview(&file, Some(&png(8, 2))).unwrap();
    let back = Package::load(&file).unwrap();
    assert_eq!(back, p, "Vorschaubild ist kein Asset");
    let z = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
    assert!(z.file_names().any(|n| n == "preview.png"));
}

#[test]
fn asset_uses_counts_layers_and_existing_asset_becomes_layer() {
    let mut p = pkg();
    let a = edit::import_asset(&mut p, "bild.png", png(40, 20)).unwrap();
    let _unused = edit::import_asset(&mut p, "rest.png", png(2, 2)).unwrap();
    assert!(edit::asset_uses(&p).is_empty(), "noch nichts benutzt");
    let i = edit::add_image_layer(&mut p, &a).unwrap();
    let j = edit::add_image_layer(&mut p, &a).unwrap();
    assert_ne!(i, j);
    let uses = edit::asset_uses(&p);
    assert_eq!(uses.get(&a), Some(&2), "zwei Ebenen zeigen dasselbe Bild");
    assert_eq!(uses.len(), 1);
    // Seitenverhältnis des Bildes (2:1) bleibt in Pixeln erhalten.
    let r = edit::rect_of(&p.theme.layers[i]);
    let (w, h) = (r.w * 1920.0, r.h * 462.0);
    assert!((w / h - 2.0).abs() < 0.01, "{w} × {h}");
    assert!(edit::add_image_layer(&mut p, "assets/gibt-es-nicht.png").is_err());
    edit::prune_assets(&mut p);
    assert_eq!(p.assets.len(), 1);
    p.validate().unwrap();
}

#[test]
fn fork_copies_theme_and_names_the_original() {
    use de_theme::model::ForkOf;
    let d = std::env::temp_dir().join(format!("de-fork-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let (src, dst, dst2) = (
        d.join("a.detheme"),
        d.join("b.detheme"),
        d.join("c.detheme"),
    );
    for f in [&src, &dst, &dst2] {
        let _ = std::fs::remove_file(f);
    }
    let mut p = pkg();
    p.theme.meta.author = "Anna".into();
    p.theme
        .layers
        .push(edit::new_layer("clock", &p.theme.canvas).unwrap().into());
    p.save_with_previews(&src, Some(&png(8, 2)), Some(b"GIF89a"))
        .unwrap();
    let parent = ForkOf {
        id: "neon".into(),
        name: "Neon".into(),
        author: "Anna".into(),
    };
    de_theme::fork(&src, &dst, "Neon (Fork)", Some(parent.clone())).unwrap();
    let f = Package::load(&dst).unwrap();
    assert_eq!(f.theme.layers, p.theme.layers);
    assert_eq!(f.theme.meta.name, "Neon (Fork)");
    assert_eq!(f.theme.meta.author, "", "Urheber ist jetzt, wer teilt");
    assert_eq!(f.theme.meta.fork_of.as_ref(), Some(&parent));
    let z = zip::ZipArchive::new(std::fs::File::open(&dst).unwrap()).unwrap();
    assert!(z.file_names().any(|n| n == "preview.png"));
    assert!(z.file_names().any(|n| n == "preview.gif"));
    // Fork eines Forks ohne neues Vorbild: das alte bleibt.
    de_theme::fork(&dst, &dst2, "Noch einer", None).unwrap();
    let g = Package::load(&dst2).unwrap();
    assert_eq!(g.theme.meta.fork_of, Some(parent));
    // Nie überschreiben.
    assert!(de_theme::fork(&src, &dst, "x", None).is_err());
    // Ohne Vorbild bleibt das Feld weg (ältere Versionen lesen die Datei weiter).
    let json = serde_json::to_string(&p.theme).unwrap();
    assert!(!json.contains("fork_of"));
}
