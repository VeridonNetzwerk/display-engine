// SPDX-License-Identifier: GPL-3.0-or-later

use de_theme::clock::LocalTime;
use de_theme::model::{Canvas, Layer, Meta, Rect, Theme};
use de_theme::{Package, Renderer, ThemeError};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("de-theme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn theme(layers: Vec<Layer>) -> Theme {
    Theme {
        format: "detheme".into(),
        version: 1,
        meta: Meta::default(),
        canvas: Canvas {
            width: 200,
            height: 100,
            background: "#000000".into(),
            refresh_ms: 1000,
            duration: 4.0,
        },
        layers: layers.into_iter().map(Into::into).collect(),
        properties: Vec::new(),
        audio: None,
    }
}

fn pkg(layers: Vec<Layer>) -> Package {
    Package {
        theme: theme(layers),
        assets: BTreeMap::new(),
    }
}

const TIME: LocalTime = LocalTime {
    year: 2026,
    month: 11,
    day: 29,
    weekday: 0,
    hour: 12,
    minute: 34,
    second: 56,
};

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn example_theme_loads_and_renders() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes/systemmonitor");
    let p = Package::load(&root).expect("Beispiel-Theme gültig");
    let mut rd = Renderer::new(p, true);
    assert_eq!(rd.size(), (1920, 462));
    assert!(rd.sensors().contains(&"cpu.load".to_string()));
    let mut v = de_sensors::Readings::new();
    v.insert("cpu.load".into(), 50.0);
    let img = rd.render(&v, &TIME);
    assert_eq!(img.dimensions(), (1920, 462));
}

#[test]
fn bar_fills_by_value() {
    let mut rd = Renderer::new(
        pkg(vec![Layer::Bar {
            rect: r(0.0, 0.0, 1.0, 1.0),
            sensor: "cpu.load".into(),
            min: 0.0,
            max: 100.0,
            color: "#ff0000".into(),
            background: "#0000ff".into(),
            radius: 0.0,
            vertical: false,
        }]),
        true,
    );
    let mut v = de_sensors::Readings::new();
    v.insert("cpu.load".into(), 25.0);
    let img = rd.render(&v, &TIME);
    assert_eq!(
        img.get_pixel(20, 50).0,
        [255, 0, 0, 255],
        "gefüllt bis 25 %"
    );
    assert_eq!(
        img.get_pixel(100, 50).0,
        [0, 0, 255, 255],
        "Rest ist Hintergrund"
    );
    // Ohne Wert: nur Hintergrund.
    let img = rd.render(&de_sensors::Readings::new(), &TIME);
    assert_eq!(img.get_pixel(20, 50).0, [0, 0, 255, 255]);
}

#[test]
fn segmented_bar_fills_from_the_bottom_with_gaps() {
    let mut p = pkg(vec![Layer::Bar {
        rect: r(0.0, 0.0, 1.0, 1.0),
        sensor: "cpu.load".into(),
        min: 0.0,
        max: 100.0,
        color: "#ff0000".into(),
        background: "#0000ff".into(),
        radius: 0.0,
        vertical: true,
    }]);
    p.theme.layers[0].fx.segments = 4;
    let mut rd = Renderer::new(p.clone(), true);
    let mut v = de_sensors::Readings::new();
    v.insert("cpu.load".into(), 50.0);
    let img = rd.render(&v, &TIME);
    let (w, h) = img.dimensions();
    let at = |f: f32| img.get_pixel(w / 2, ((h as f32) * f) as u32).0;
    assert_eq!(at(0.125), [0, 0, 255, 255], "oben leer");
    assert_eq!(at(0.625), [255, 0, 0, 255], "drittes Viertel leuchtet");
    assert_eq!(at(0.875), [255, 0, 0, 255], "unterstes Viertel leuchtet");
    assert_eq!(
        at(0.75),
        [0, 0, 255, 255],
        "Lücke zwischen zwei Abschnitten"
    );

    // Umgekehrt: von oben.
    p.theme.layers[0].fx.reverse = true;
    let img = Renderer::new(p, true).render(&v, &TIME);
    let at = |f: f32| img.get_pixel(w / 2, ((h as f32) * f) as u32).0;
    assert_eq!(at(0.125), [255, 0, 0, 255]);
    assert_eq!(at(0.875), [0, 0, 255, 255]);
}

#[test]
fn text_and_clock_draw_something() {
    let style = de_theme::model::TextStyle {
        font: "Segoe UI".into(),
        bold: true,
        size: 0.6,
        color: "#ffffff".into(),
        align: de_theme::model::Align::Center,
        gdi: false,
        gradient: String::new(),
        gradient_dir: 0,
    };
    let mut rd = Renderer::new(
        pkg(vec![Layer::Clock {
            rect: r(0.0, 0.0, 1.0, 1.0),
            format: de_theme::model::ClockFormat::Time,
            style,
        }]),
        true,
    );
    let img = rd.render(&de_sensors::Readings::new(), &TIME);
    let lit = img.pixels().filter(|p| p[0] > 128).count();
    assert!(lit > 300, "Uhrzeit sichtbar ({lit} helle Pixel)");
}

#[test]
fn text_box_is_tight_and_scale_independent() {
    for gdi in [false, true] {
        let style = de_theme::model::TextStyle {
            font: "Segoe UI".into(),
            bold: false,
            size: 0.2,
            color: "#ffffff".into(),
            align: de_theme::model::Align::Left,
            gdi,
            gradient: String::new(),
            gradient_dir: 0,
        };
        // breites Rechteck, kurzer Text: der Kasten soll nur den Text umfassen
        let p = pkg(vec![Layer::Text {
            rect: r(0.1, 0.1, 0.8, 0.3),
            text: "Hi".into(),
            style,
        }]);
        let mut a = Renderer::new(p.clone(), true);
        let img1 = a.render(&de_sensors::Readings::new(), &TIME);
        let b1 = a.text_box(0).expect("Kasten gemerkt");
        assert!(b1.w < 0.3, "Kasten eng am Text ({b1:?})");
        assert!(b1.x >= 0.09 && b1.y >= 0.05);
        let mut b = Renderer::new(p, true);
        b.set_scale(2.0);
        let img2 = b.render(&de_sensors::Readings::new(), &TIME);
        assert_eq!(img2.width(), img1.width() * 2);
        let b2 = b.text_box(0).unwrap();
        assert!(
            (b1.x - b2.x).abs() < 0.02 && (b1.w - b2.w).abs() < 0.02,
            "{b1:?} {b2:?}"
        );
    }
}

#[test]
fn graph_keeps_history() {
    let mut rd = Renderer::new(
        pkg(vec![Layer::Graph {
            rect: r(0.0, 0.0, 1.0, 1.0),
            sensor: "net.down".into(),
            min: 0.0,
            max: 100.0,
            color: "#00ff00".into(),
            points: 4,
        }]),
        true,
    );
    let mut v = de_sensors::Readings::new();
    for x in [10.0, 90.0, 10.0, 90.0, 10.0] {
        v.insert("net.down".into(), x);
        rd.render(&v, &TIME);
    }
    let img = rd.render(&v, &TIME);
    assert!(img.pixels().any(|p| p[1] > 200), "Linie gezeichnet");
}

#[test]
fn validation_rejects_bad_themes() {
    let bad_color = pkg(vec![Layer::Rect {
        rect: r(0.0, 0.0, 1.0, 1.0),
        color: "rot".into(),
        radius: 0.0,
    }]);
    assert!(matches!(
        bad_color.validate(),
        Err(ThemeError::Layer { layer: 1, .. })
    ));

    let bad_sensor = pkg(vec![Layer::Bar {
        rect: r(0.0, 0.0, 1.0, 1.0),
        sensor: "cpu.lsat".into(),
        min: 0.0,
        max: 100.0,
        color: "#ffffff".into(),
        background: "#000000".into(),
        radius: 0.0,
        vertical: false,
    }]);
    let e = bad_sensor.validate().unwrap_err().to_string();
    assert!(e.contains("unbekannter Sensor"), "{e}");

    let missing_image = pkg(vec![Layer::Image {
        rect: r(0.0, 0.0, 1.0, 1.0),
        src: "assets/fehlt.png".into(),
        cover: false,
    }]);
    assert!(missing_image.validate().is_err());

    let mut newer = pkg(vec![]);
    newer.theme.version = 99;
    assert_eq!(newer.validate(), Err(ThemeError::Version(99)));

    let mut huge = pkg(vec![]);
    huge.theme.canvas.width = 100_000;
    assert!(matches!(huge.validate(), Err(ThemeError::Canvas(_))));
}

#[test]
fn unknown_fields_and_scripts_are_rejected() {
    let mut files = BTreeMap::new();
    files.insert(
        "theme.json".into(),
        br#"{"format":"detheme","version":1,"meta":{},"canvas":{"width":100,"height":100},
            "layers":[{"type":"script","code":"alert(1)"}]}"#
            .to_vec(),
    );
    assert!(matches!(
        Package::from_files(files),
        Err(ThemeError::Json(_))
    ));
}

#[test]
fn unsafe_names_are_never_used() {
    use de_theme::package::safe_name;
    assert!(safe_name("theme.json"));
    assert!(safe_name("assets/Hintergrund 1.png"));
    assert!(!safe_name("../theme.json"));
    assert!(!safe_name("assets/../../x.dll"));
    assert!(!safe_name("assets/sub/x.png"));
    assert!(!safe_name("assets\\x.png"));
    assert!(!safe_name("C:/Windows/x.png"));
    assert!(!safe_name("assets/.versteckt"));
}

#[test]
fn zip_round_trip_with_asset() {
    let d = dir("zip");
    let mut img = Vec::new();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 255, 0, 255]))
        .write_to(&mut std::io::Cursor::new(&mut img), image::ImageFormat::Png)
        .unwrap();
    let mut p = pkg(vec![Layer::Image {
        rect: r(0.0, 0.0, 1.0, 1.0),
        src: "assets/gruen.png".into(),
        cover: true,
    }]);
    p.assets.insert("assets/gruen.png".into(), img);
    let file = d.join("test.detheme");
    p.save(&file).unwrap();
    let back = Package::load(&file).unwrap();
    assert_eq!(back, p);
    let out = Renderer::new(back, true).render(&de_sensors::Readings::new(), &TIME);
    assert_eq!(out.get_pixel(100, 50).0, [0, 255, 0, 255]);
}

#[test]
fn zip_with_foreign_and_traversal_entries_is_safe() {
    let d = dir("evil");
    let file = d.join("evil.detheme");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("theme.json", o).unwrap();
        z.write_all(
            br#"{"format":"detheme","version":1,"meta":{},"canvas":{"width":100,"height":100}}"#,
        )
        .unwrap();
        z.start_file("../../boese.txt", o).unwrap();
        z.write_all(b"x").unwrap();
        z.start_file("assets/../theme.json", o).unwrap();
        z.write_all(b"{}").unwrap();
        z.finish().unwrap();
    }
    let p = Package::load(&file).unwrap();
    assert!(
        p.assets.is_empty(),
        "nichts Fremdes übernommen: {:?}",
        p.assets.keys()
    );
    assert!(!d.join("boese.txt").exists());
    assert!(!d.parent().unwrap().join("boese.txt").exists());
}

#[test]
fn missing_file_and_missing_json() {
    assert_eq!(
        Package::load(&dir("leer").join("gibtsnicht.detheme")),
        Err(ThemeError::Missing)
    );
    assert_eq!(Package::load(&dir("ohnejson")), Err(ThemeError::NoJson));
}

fn schema() -> serde_json::Value {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/formats/detheme-1.schema.json");
    serde_json::from_slice(&std::fs::read(root).unwrap()).unwrap()
}

/// Der Server prüft hochgeladene Themes mit diesem Schema. Jeder Sensor, den das Programm
/// kennt, muss also hineinpassen, sonst lehnt der Server ein gültiges Theme ab.
#[test]
fn schema_accepts_every_sensor_the_program_knows() {
    let schema = schema();
    let pattern =
        regex::Regex::new(schema["$defs"]["sensor"]["pattern"].as_str().unwrap()).unwrap();
    let mut ids: Vec<String> = de_sensors::fixed_ids().map(str::to_string).collect();
    ids.extend(
        [
            "cpu.core.0.load",
            "cpu.core.15.load",
            "drive.0.temp",
            "drive.3.temp",
        ]
        .map(String::from),
    );
    ids.extend((1..=de_sensors::BOARD_FANS).map(|n| format!("board.fan.{n}")));
    ids.extend(["load", "used", "free", "total"].map(|w| format!("disk.C.{w}")));
    for id in &ids {
        assert!(
            de_sensors::unit_of(id).is_some(),
            "{id} unbekannt im Programm"
        );
        assert!(
            pattern.is_match(id),
            "{id} fehlt im Schema (docs/formats/detheme-1.schema.json)"
        );
    }
    for bad in [
        "gpu.nope",
        "cpu.load.x",
        "board.fan.0",
        "disk.c.load",
        "",
        "x",
    ] {
        assert!(de_sensors::unit_of(bad).is_none(), "{bad}");
        assert!(!pattern.is_match(bad), "{bad} sollte nicht passen");
    }
}

/// Jede Auswahl (Zahlenformat, Uhrformat, Animation) so, wie serde sie schreibt, steht im Schema.
#[test]
fn schema_accepts_every_format_the_program_writes() {
    use de_theme::model::{Anim, ClockFormat, ValueFormat};
    let schema = schema();
    let layers = schema["$defs"]["layer"]["oneOf"].as_array().unwrap();
    let enum_of = |ty: &str, prop: &str| -> Vec<String> {
        let l = layers
            .iter()
            .find(|l| l["properties"]["type"]["const"] == ty)
            .unwrap();
        l["properties"][prop]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    let json = |v: serde_json::Value| v.as_str().unwrap().to_string();
    let values = enum_of("sensor", "format");
    for f in ValueFormat::ALL {
        let s = json(serde_json::to_value(f).unwrap());
        assert!(values.contains(&s), "Zahlenformat {s} fehlt im Schema");
    }
    let clocks = enum_of("clock", "format");
    for f in [
        ClockFormat::Time,
        ClockFormat::TimeSeconds,
        ClockFormat::DateLong,
        ClockFormat::DateShort,
        ClockFormat::Weekday,
        ClockFormat::DateIso,
        ClockFormat::WeekdayShort,
        ClockFormat::WeekdayShortEn,
        ClockFormat::Year,
        ClockFormat::Month,
        ClockFormat::Day,
        ClockFormat::Hour,
        ClockFormat::Minute,
        ClockFormat::Hour12,
        ClockFormat::Second,
    ] {
        let s = json(serde_json::to_value(f).unwrap());
        assert!(clocks.contains(&s), "Uhrformat {s} fehlt im Schema");
    }
    let anims: Vec<String> = schema["$defs"]["fx"]["properties"]["anim"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    for a in Anim::ALL {
        let s = json(serde_json::to_value(a).unwrap());
        assert!(anims.contains(&s), "Animation {s} fehlt im Schema");
    }
}
