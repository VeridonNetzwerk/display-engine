// SPDX-License-Identifier: GPL-3.0-or-later
//! Import and export with self-built files (no foreign files in the repository).

use de_convert::nrbf::build::W;
use de_convert::{ConvertError, Status};
use de_theme::model::{ClockFormat, Layer, ValueFormat};
use std::path::PathBuf;

fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(w, h, image::Rgba([rgb[0], rgb[1], rgb[2], 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("de-convert-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ---------------------------------------------------------------------------- .turtheme

const LIB: i32 = 2;
const DRAWING: i32 = 3;

/// Builds a small `.turtheme` following the format specification (TURZX V3.07).
struct T {
    w: W,
    next: i32,
}

impl T {
    fn id(&mut self) -> i32 {
        self.next += 1;
        self.next
    }
    fn color_argb(&mut self, argb: u32) {
        let id = -self.id();
        self.w.class(
            id,
            "System.Drawing.Color",
            &[("value", 0, 9), ("knownColor", 0, 7), ("state", 0, 7)],
            DRAWING,
        );
        self.w.i64(argb as i64).i16(0).i16(2);
    }
    fn color_known(&mut self, k: i16) {
        let id = -self.id();
        self.w.class(
            id,
            "System.Drawing.Color",
            &[("value", 0, 9), ("knownColor", 0, 7), ("state", 0, 7)],
            DRAWING,
        );
        self.w.i64(0).i16(k).i16(1);
    }
    fn string(&mut self, s: &str) {
        let id = self.id();
        self.w.string(id, s);
    }
    fn m_data(&mut self, name: &str, value: &str, show_unit: bool) {
        let id = self.id();
        self.w.class(
            id,
            "UsbMonitorL.M_Data",
            &[
                ("<DataName>k__BackingField", 1, 0),
                ("<SubName>k__BackingField", 1, 0),
                ("_Value", 1, 0),
                ("<ShowUnit>k__BackingField", 0, 1),
            ],
            LIB,
        );
        self.string(name);
        self.w.null();
        self.string(value);
        self.w.u8(show_unit as u8);
    }
    fn font(&mut self, family: &str, pt: i32, bold: bool, align: i32) {
        let id = self.id();
        self.w.class(
            id,
            "UsbMonitorL.FontConfig",
            &[
                ("name", 1, 0),
                ("size", 0, 8),
                ("isBold", 0, 1),
                ("color", 4, 0),
                ("alignment", 4, 0),
            ],
            LIB,
        );
        self.string(family);
        self.w.i32(pt).u8(bold as u8);
        self.color_known(164); // White
        let aid = self.id();
        self.w
            .class(aid, "UsbMonitorL.TextAlignment", &[("index", 0, 8)], LIB);
        self.w.i32(align);
    }
    /// Text/data element: GraphItem with m_data and fontConfig.
    fn text(&mut self, id: i32, kind: &str, x: i32, y: i32, data: &str, value: &str) {
        self.w.class(
            id,
            "UsbMonitorL.GraphItem",
            &[
                ("<TypeName>k__BackingField", 1, 0),
                ("posX", 0, 8),
                ("posY", 0, 8),
                ("hide", 0, 1),
                ("m_data", 4, 0),
                ("fontConfig", 4, 0),
            ],
            LIB,
        );
        self.string(kind);
        self.w.i32(x).i32(y).u8(0);
        self.m_data(data, value, true);
        self.font("Arial", 24, true, 0);
    }
}

fn turtheme(extra_class: Option<&str>) -> Vec<u8> {
    let mut t = T {
        w: W::new(1),
        next: 100,
    };
    t.w.library(
        LIB,
        "UsbMonitorL, Version=3.1.1.1, Culture=neutral, PublicKeyToken=null",
    );
    t.w.library(DRAWING, "System.Drawing, Version=4.0.0.0");
    t.w.class(
        1,
        "UsbMonitorL.Theme",
        &[
            ("name", 1, 0),
            ("isLanscape", 0, 1),
            ("width", 0, 8),
            ("height", 0, 8),
            ("themePath", 1, 0),
            ("GraphList", 4, 0),
        ],
        LIB,
    );
    t.string("Probe");
    t.w.u8(1).i32(1920).i32(480);
    t.string(r"C:\Users\Autor\geheim\Probe.turtheme");
    t.w.reference(10);
    // ObservableCollection → List → _items
    t.w.class(
        10,
        "System.Collections.ObjectModel.ObservableCollection`1[[UsbMonitorL.GraphItem]]",
        &[("Collection`1+items", 3, 0)],
        LIB,
    );
    t.w.u8(0x04)
        .i32(11)
        .s("System.Collections.Generic.List`1[[UsbMonitorL.GraphItem]]");
    t.w.i32(2).s("_items").s("_size").u8(5).u8(0).u8(8);
    t.w.reference(12).i32(7);
    // Field with 8 slots, 7 occupied
    t.w.u8(0x10).i32(12).i32(8);
    for id in 20..27 {
        t.w.reference(id);
    }
    t.w.null();
    // 20: Background image
    t.w.class(
        20,
        "UsbMonitorL.GraphImage",
        &[
            ("bitmap", 4, 0),
            ("ImgName", 1, 0),
            ("GraphItem+<TypeName>k__BackingField", 1, 0),
            ("GraphItem+posX", 0, 8),
            ("GraphItem+posY", 0, 8),
        ],
        LIB,
    );
    t.w.class(30, "System.Drawing.Bitmap", &[("Data", 7, 2)], DRAWING);
    t.w.bytes(31, &png(1920, 480, [10, 20, 30]));
    t.string(r"D:\Bilder\hintergrund.png");
    t.string("Image");
    t.w.i32(0).i32(0);
    // 21: Fixed text
    t.text(21, "Text", 100, 50, "StaticText", "Hallo");
    // 22: CPU load with unit
    t.text(22, "Data", 100, 120, "CPULOAD", "88");
    // 23: CPU temperature → lost
    t.text(23, "Data", 100, 190, "CPUTEMP", "88");
    // 24: GPU load bar
    t.w.class(
        24,
        "UsbMonitorL.GraphStatuBar",
        &[
            ("direction", 0, 8),
            ("width", 0, 8),
            ("height", 0, 8),
            ("useSubsection", 0, 1),
            ("FrontColor", 4, 0),
            ("BackColor", 4, 0),
            ("GraphItem+<TypeName>k__BackingField", 1, 0),
            ("GraphItem+posX", 0, 8),
            ("GraphItem+posY", 0, 8),
            ("GraphItem+m_data", 4, 0),
        ],
        LIB,
    );
    t.w.i32(0).i32(300).i32(20).u8(0);
    t.color_argb(0xFF00FF00);
    t.color_known(35);
    t.string("StatuBar");
    t.w.i32(600).i32(100);
    t.m_data("GPULOAD", "50", false);
    // 25: RAM load ring
    t.w.class(
        25,
        "UsbMonitorL.GraphArchBar",
        &[
            ("archWidth", 0, 8),
            ("diameter", 0, 8),
            ("startPer", 0, 8),
            ("totalAngel", 0, 8),
            ("useBlock", 0, 1),
            ("FrontColor", 4, 0),
            ("BackColor", 4, 0),
            ("GraphItem+<TypeName>k__BackingField", 1, 0),
            ("GraphItem+posX", 0, 8),
            ("GraphItem+posY", 0, 8),
            ("GraphItem+m_data", 4, 0),
        ],
        LIB,
    );
    t.w.i32(20).i32(200).i32(25).i32(270).u8(0);
    t.color_argb(0xFFFF0000);
    t.color_known(95);
    t.string("ArchBar");
    t.w.i32(1000).i32(100);
    t.m_data("RAMLOAD", "50", false);
    // 26: Time with seconds
    t.text(26, "Data", 1500, 100, "TIME", "12:00:00");
    if let Some(c) = extra_class {
        t.w.class(90, c, &[("x", 0, 8)], LIB);
        t.w.i32(1);
    }
    let mut b = t.w.end();
    // As in the original: zeros after the end.
    b.extend_from_slice(&[0u8; 4096]);
    b
}

#[test]
fn turtheme_imports_with_report() {
    let d = tmp("tt");
    let f = d.join("Probe.turtheme");
    std::fs::write(&f, turtheme(None)).unwrap();
    let i = de_convert::import(&f).unwrap();
    let t = &i.package.theme;
    assert_eq!((t.canvas.width, t.canvas.height), (1920, 480));
    assert_eq!(t.meta.name, "Probe");
    // No path from the author's PC in the result
    let json = serde_json_like(&i.package);
    assert!(
        !json.contains("Autor") && !json.contains("Bilder"),
        "{json}"
    );

    let kinds: Vec<&str> = t
        .layers
        .iter()
        .map(|l| de_theme::edit::kind_of(l))
        .collect();
    assert_eq!(
        kinds,
        ["image", "text", "sensor", "sensor", "bar", "ring", "clock"]
    );
    match &*t.layers[2] {
        Layer::Sensor {
            sensor,
            format,
            suffix,
            style,
            ..
        } => {
            assert_eq!(sensor, "cpu.load");
            assert_eq!(*format, ValueFormat::Value);
            assert_eq!(suffix, "%", "ShowUnit hängt das Zeichen wie im Original an");
            // 24 pt = 32 px at 96 dpi
            assert!((style.size * 480.0 - 32.0).abs() < 0.01);
            assert_eq!(style.color, "#ffffff");
        }
        l => panic!("{l:?}"),
    }
    match &*t.layers[4] {
        Layer::Bar {
            sensor,
            color,
            background,
            rect,
            ..
        } => {
            assert_eq!(sensor, "gpu.load");
            assert_eq!(color, "#00ff00");
            assert_eq!(background, "#000000");
            assert!((rect.w * 1920.0 - 300.0).abs() < 0.01);
        }
        l => panic!("{l:?}"),
    }
    match &*t.layers[5] {
        Layer::Ring {
            start,
            sweep,
            color,
            background,
            thickness,
            rect,
            ..
        } => {
            assert_eq!(*start, 90.0, "25 % = drei Uhr");
            assert_eq!(*sweep, 270.0);
            assert_eq!(color, "#ff0000");
            assert_eq!(background, "#d3d3d3", "LightGray");
            // Width rounded up to odd: 21 px
            assert!((thickness * 480.0 - 21.0).abs() < 0.01);
            // Center stays at posX + diameter/2
            assert!(((rect.x + rect.w / 2.0) * 1920.0 - 1100.0).abs() < 0.01);
        }
        l => panic!("{l:?}"),
    }
    assert!(matches!(
        &*t.layers[6],
        Layer::Clock {
            format: ClockFormat::Time,
            ..
        }
    ));
    let lost: Vec<&str> = i
        .report
        .entries
        .iter()
        .filter(|e| e.status == Status::Lost)
        .map(|e| e.element.as_str())
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
    assert!(i.report.counts().0 >= 3);
}

/// Rough: all texts of the package concatenated (for the path check).
fn serde_json_like(p: &de_theme::Package) -> String {
    format!("{:?}{:?}", p.theme, p.assets.keys().collect::<Vec<_>>())
}

#[test]
fn turtheme_with_foreign_class_is_rejected() {
    let d = tmp("tt-bad");
    let f = d.join("Böse.turtheme");
    std::fs::write(&f, turtheme(Some("System.Windows.Data.ObjectDataProvider"))).unwrap();
    assert_eq!(
        de_convert::import(&f).unwrap_err(),
        ConvertError::UnknownClass("System.Windows.Data.ObjectDataProvider".into())
    );
    // Broken file: truncated
    let mut b = turtheme(None);
    b.truncate(300);
    std::fs::write(&f, b).unwrap();
    assert!(matches!(de_convert::import(&f), Err(ConvertError::Nrbf(_))));
    // No NRBF at all
    std::fs::write(&f, b"PK\x03\x04 kein theme").unwrap();
    assert!(de_convert::import(&f).is_err());
}

// ---------------------------------------------------------------------------- .data

fn data_file() -> Vec<u8> {
    let mut w = W::new(1);
    w.library(2, "Lcd, Version=1.0.0.0");
    w.class(
        1,
        "Lcd.ThemeConfig",
        &[
            ("<isLanscape>k__BackingField", 0, 1),
            ("<backImg>k__BackingField", 4, 0),
            ("<barList>k__BackingField", 4, 0),
            ("<tipList>k__BackingField", 4, 0),
        ],
        2,
    );
    w.u8(1).reference(10).reference(20).reference(30);
    w.class(10, "System.Drawing.Bitmap", &[("Data", 7, 2)], 2);
    w.reference(11);
    w.bytes(11, &png(480, 320, [0, 0, 80]));
    // barList: list with one bar
    w.class(
        20,
        "System.Collections.Generic.List`1[[Lcd.TBar]]",
        &[("_items", 5, 0), ("_size", 0, 8)],
        2,
    );
    w.reference(21).i32(1);
    w.u8(0x10).i32(21).i32(1).reference(22);
    w.class(
        22,
        "Lcd.TBar",
        &[
            ("TItem+<itemName>k__BackingField", 1, 0),
            ("TItem+<enabled>k__BackingField", 0, 1),
            ("TItem+<posX>k__BackingField", 0, 8),
            ("TItem+<posY>k__BackingField", 0, 8),
            ("<length>k__BackingField", 0, 8),
            ("<height>k__BackingField", 0, 8),
        ],
        2,
    );
    w.string(23, "CpuLoad")
        .u8(1)
        .i32(10)
        .i32(200)
        .i32(150)
        .i32(0);
    // tipList: one fixed text
    w.class(
        30,
        "System.Collections.Generic.List`1[[Lcd.TTip]]",
        &[("_items", 5, 0), ("_size", 0, 8)],
        2,
    );
    w.reference(31).i32(1);
    w.u8(0x10).i32(31).i32(1).reference(32);
    w.class(
        32,
        "Lcd.TTip",
        &[
            ("<content>k__BackingField", 1, 0),
            ("<posX>k__BackingField", 0, 8),
            ("<posY>k__BackingField", 0, 8),
            ("<W>k__BackingField", 0, 8),
            ("<H>k__BackingField", 0, 8),
            ("<size>k__BackingField", 0, 11),
        ],
        2,
    );
    w.string(33, "CPU 温度")
        .i32(10)
        .i32(10)
        .i32(200)
        .i32(40)
        .f32(20.0);
    w.end()
}

#[test]
fn data_theme_imports() {
    let d = tmp("data");
    let f = d.join("alt.data");
    std::fs::write(&f, data_file()).unwrap();
    let i = de_convert::import(&f).unwrap();
    let t = &i.package.theme;
    assert_eq!((t.canvas.width, t.canvas.height), (480, 320));
    let kinds: Vec<&str> = t
        .layers
        .iter()
        .map(|l| de_theme::edit::kind_of(l))
        .collect();
    assert_eq!(kinds, ["image", "text", "bar"]);
    match &*t.layers[2] {
        Layer::Bar { rect, sensor, .. } => {
            assert_eq!(sensor, "cpu.load");
            // without height: 13 px as in the original
            assert!((rect.h * 320.0 - 13.0).abs() < 0.01);
        }
        l => panic!("{l:?}"),
    }
    assert!(matches!(&*t.layers[1], Layer::Text { text, .. } if text == "CPU 温度"));
}

// ---------------------------------------------------------------------------- Turing

const YAML: &str = r##"---
author: "Test"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
  DISPLAY_RGB_LED: 0, 0, 255
static_images:
  BACKGROUND:
    PATH: background.png
    X: 0
    Y: 0
    WIDTH: 480
    HEIGHT: 320
  OUTSIDE:
    PATH: ../geheim.png
    X: 0
    Y: 0
static_text:
  LABEL:
    TEXT: "CPU"
    X: 10
    Y: 10
    FONT: roboto-mono/RobotoMono-Bold.ttf
    FONT_SIZE: 20
    FONT_COLOR: 255, 255, 255
    BACKGROUND_IMAGE: background.png
STATS:
  CPU:
    PERCENTAGE:
      INTERVAL: 1
      TEXT:
        SHOW: True
        SHOW_UNIT: True
        X: 100
        Y: 10
        FONT_SIZE: 20
        FONT_COLOR: white
        BACKGROUND_IMAGE: background.png
      GRAPH:
        SHOW: True
        X: 10
        Y: 50
        WIDTH: 200
        HEIGHT: 20
        MIN_VALUE: 0
        MAX_VALUE: 100
        BAR_COLOR: 0, 255, 0
        BACKGROUND_IMAGE: background.png
    TEMPERATURE:
      TEXT:
        SHOW: True
        X: 300
        Y: 10
  MEMORY:
    INTERVAL: 5
    VIRTUAL:
      RADIAL:
        SHOW: True
        X: 380
        Y: 200
        RADIUS: 50
        WIDTH: 10
        ANGLE_START: 120
        ANGLE_END: 60
        CLOCKWISE: True
        BAR_COLOR: "#ff8800"
        BACKGROUND_IMAGE: background.png
      LINE_GRAPH:
        SHOW: False
        X: 0
        Y: 0
  DATE:
    INTERVAL: 1
    HOUR:
      TEXT:
        SHOW: True
        FORMAT: medium
        X: 10
        Y: 280
        BACKGROUND_COLOR: 0, 0, 0
  WEATHER:
    TEMPERATURE:
      TEXT:
        SHOW: True
        X: 270
        Y: 200
        WIDTH: 200
        ANCHOR: rt
"##;

fn turing_dir() -> PathBuf {
    let d = tmp("turing").join("themes").join("Probe");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("theme.yaml"), YAML).unwrap();
    std::fs::write(d.join("background.png"), png(480, 320, [20, 20, 20])).unwrap();
    std::fs::write(d.parent().unwrap().join("geheim.png"), png(4, 4, [1, 1, 1])).unwrap();
    d
}

#[test]
fn turing_yaml_imports() {
    let d = turing_dir();
    let i = de_convert::import(&d).unwrap();
    let t = &i.package.theme;
    assert_eq!((t.canvas.width, t.canvas.height), (480, 320));
    let kinds: Vec<&str> = t
        .layers
        .iter()
        .map(|l| de_theme::edit::kind_of(l))
        .collect();
    // Image, text, CPU text, bar, (field), CPU temperature, ring, (field behind the clock), clock,
    // (field), weather temperature
    assert_eq!(
        kinds,
        [
            "image", "text", "sensor", "bar", "rect", "sensor", "ring", "rect", "clock", "rect",
            "sensor"
        ]
    );
    let st = |k: &str| {
        i.report
            .entries
            .iter()
            .find(|e| e.element == k)
            .map(|e| e.status)
    };
    assert_eq!(
        st("static_images.OUTSIDE"),
        Some(Status::Lost),
        "kein Ausbruch über .."
    );
    assert_eq!(
        st("display.DISPLAY_RGB_LED"),
        None,
        "LED-Farbe ist Geräteeinstellung, nicht im Bericht"
    );
    assert_eq!(st("CPU.TEMPERATURE.TEXT"), Some(Status::Approx));
    assert_eq!(st("WEATHER.TEMPERATURE.TEXT"), Some(Status::Approx));
    assert_eq!(st("CPU.PERCENTAGE.GRAPH"), Some(Status::Taken));
    assert_eq!(
        st("MEMORY.VIRTUAL.LINE_GRAPH"),
        None,
        "SHOW: False wird nicht gemeldet"
    );
    match &*t.layers[10] {
        // With WIDTH, X is the left edge of the box, ANCHOR r aligns to the right inside it.
        Layer::Sensor { rect, style, .. } => {
            assert_eq!((rect.x * 480.0).round(), 270.0);
            assert_eq!((rect.w * 480.0).round(), 200.0);
            assert_eq!(style.align, de_theme::model::Align::Right);
        }
        l => panic!("{l:?}"),
    }
    match &*t.layers[6] {
        Layer::Ring { start, sweep, .. } => {
            // PIL 120° (four o'clock) → 210° for us, circumference 300°
            assert_eq!(*start, 210.0);
            assert_eq!(*sweep, 300.0);
        }
        l => panic!("{l:?}"),
    }
    assert!(matches!(
        &*t.layers[8],
        Layer::Clock {
            format: ClockFormat::TimeSeconds,
            ..
        }
    ));
}

#[test]
fn turing_export_round_trips() {
    let src = turing_dir();
    let i = de_convert::import(&src).unwrap();
    let out = tmp("export").join("themes").join("Export");
    let r = de_convert::export_turing(&i.package, &out).unwrap();
    assert!(out.join("theme.yaml").is_file());
    assert!(out.join("background.png").is_file());
    assert!(out.join("preview.png").is_file());
    let yaml = std::fs::read_to_string(out.join("theme.yaml")).unwrap();
    assert!(yaml.contains("DISPLAY_SIZE: '3.5\"'"), "{yaml}");
    assert!(yaml.contains("DISPLAY_ORIENTATION: landscape"));
    // Reading it in again: the same values come out.
    let back = de_convert::import(&out).unwrap();
    let sensors = |t: &de_theme::Theme| {
        let mut v: Vec<String> = t
            .layers
            .iter()
            .filter_map(|l| {
                l.sensor()
                    .map(|s| format!("{}:{s}", de_theme::edit::kind_of(l)))
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(sensors(&back.package.theme), sensors(&i.package.theme));
    assert_eq!(r.counts().2, 0, "{}", r.to_text(true));
}

#[test]
fn export_reports_duplicates_and_unknown_values() {
    let mut p = de_theme::Package {
        theme: de_theme::edit::blank(1920, 462, "x"),
        assets: Default::default(),
    };
    for k in ["sensor", "sensor"] {
        p.theme.layers.push(
            de_theme::edit::new_layer(k, &p.theme.canvas)
                .unwrap()
                .into(),
        );
    }
    let mut g = de_theme::edit::new_layer("sensor", &p.theme.canvas).unwrap();
    if let Layer::Sensor { sensor, .. } = &mut g {
        *sensor = "gpu.power".into();
    }
    p.theme.layers.push(g.into());
    let out = tmp("dup").join("X");
    let r = de_convert::export_turing(&p, &out).unwrap();
    assert_eq!(r.counts().2, 2, "{}", r.to_text(true));
    let txt = r.to_text(false);
    assert!(
        txt.contains("only once") && txt.contains("no such value"),
        "{txt}"
    );
    // 1920×462 fits best on 8.8″ landscape
    let yaml = std::fs::read_to_string(out.join("theme.yaml")).unwrap();
    assert!(
        yaml.contains("'8.8\"'") && yaml.contains("landscape"),
        "{yaml}"
    );
}

#[test]
fn turzx_export_reads_back() {
    let mut p = de_theme::Package {
        theme: de_theme::edit::blank(1920, 480, "Hin und zurück"),
        assets: Default::default(),
    };
    p.theme.canvas.background = "#102030".into();
    for k in [
        "rect", "text", "sensor", "clock", "bar", "ring", "graph", "rect",
    ] {
        p.theme.layers.push(
            de_theme::edit::new_layer(k, &p.theme.canvas)
                .unwrap()
                .into(),
        );
    }
    let out = tmp("turzx").join("Hin und zurück.turtheme");
    let r = de_convert::export_turzx(&p, &out).unwrap();
    let (_, _, lost) = r.counts();
    assert_eq!(
        lost,
        1,
        "nur der Verlauf geht verloren: {}",
        r.to_text(true)
    );
    // Only classes from real TURZX themes; our reader accepts the file.
    assert_eq!(de_convert::detect(&out), Some(de_convert::Format::Turtheme));
    let back = de_convert::import(&out).unwrap();
    let t = &back.package.theme;
    assert_eq!((t.canvas.width, t.canvas.height), (1920, 480));
    let kinds: Vec<&str> = t
        .layers
        .iter()
        .map(|e| match &e.layer {
            Layer::Image { .. } => "image",
            Layer::Sensor { .. } => "sensor",
            Layer::Clock { .. } => "clock",
            Layer::Bar { .. } => "bar",
            Layer::Ring { .. } => "ring",
            _ => "other",
        })
        .collect();
    // Image at the bottom (background, area, text), then the live parts, an image again at the top.
    assert_eq!(
        kinds,
        ["image", "sensor", "clock", "bar", "ring", "image"],
        "{}",
        back.report.to_text(true)
    );
    // Wrong size is rejected.
    p.theme.canvas.width = 1000;
    assert!(de_convert::export_turzx(&p, &tmp("turzx2").join("x.turtheme")).is_err());
}

/// Small theme with all layer types and one image.
fn all_kinds() -> de_theme::Package {
    let mut p = de_theme::Package {
        theme: de_theme::edit::blank(800, 480, "Alles"),
        assets: Default::default(),
    };
    p.theme.canvas.background = "#102030".into();
    p.assets
        .insert("assets/bild.png".into(), png(40, 20, [200, 10, 10]));
    for k in ["rect", "text", "sensor", "clock", "bar", "ring", "graph"] {
        p.theme.layers.push(
            de_theme::edit::new_layer(k, &p.theme.canvas)
                .unwrap()
                .into(),
        );
    }
    p.theme.layers.push(
        Layer::Image {
            rect: de_theme::model::Rect {
                x: 0.1,
                y: 0.1,
                w: 0.2,
                h: 0.2,
            },
            src: "assets/bild.png".into(),
            cover: true,
        }
        .into(),
    );
    p
}

fn kinds(t: &de_theme::model::Theme) -> Vec<&'static str> {
    t.layers
        .iter()
        .map(|e| match &e.layer {
            Layer::Rect { .. } => "rect",
            Layer::Text { .. } => "text",
            Layer::Sensor { .. } => "sensor",
            Layer::Clock { .. } => "clock",
            Layer::Bar { .. } => "bar",
            Layer::Ring { .. } => "ring",
            Layer::Graph { .. } => "graph",
            Layer::Image { .. } => "image",
            Layer::Video { .. } => "video",
            Layer::Cover { .. } => "cover",
            Layer::Visualizer { .. } => "visualizer",
            Layer::Model { .. } => "model",
            Layer::Particles { .. } => "particles",
        })
        .collect()
}

/// Two rectangles are (in pixels) almost identical.
fn near(a: &de_theme::model::Rect, b: &de_theme::model::Rect, w: f32, h: f32) -> bool {
    (a.x - b.x).abs() * w < 1.5
        && (a.y - b.y).abs() * h < 1.5
        && (a.w - b.w).abs() * w < 1.5
        && (a.h - b.h).abs() * h < 1.5
}

#[test]
fn libre_panel_export_reads_back() {
    let p = all_kinds();
    let out = tmp("lp").join("Alles");
    let r = de_convert::export_libre_panel(&p, &out).unwrap();
    assert_eq!(r.counts().2, 0, "{}", r.to_text(true));
    assert!(out.join("assets/bild.png").is_file());
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("theme.json")).unwrap()).unwrap();
    assert_eq!(v["format"], "libre-panel-theme/1");
    assert_eq!(
        de_convert::detect(&out),
        Some(de_convert::Format::LibrePanel)
    );
    let back = de_convert::import(&out).unwrap();
    let t = &back.package.theme;
    assert_eq!((t.canvas.width, t.canvas.height), (800, 480));
    assert!(
        t.canvas.background.starts_with("#102030"),
        "{}",
        t.canvas.background
    );
    assert_eq!(kinds(t), kinds(&p.theme), "{}", back.report.to_text(true));
    // Position of the non-text layers stays pixel-exact, ring angles and sensors too.
    for (a, b) in p.theme.layers.iter().zip(&t.layers) {
        match (&a.layer, &b.layer) {
            (
                Layer::Ring {
                    rect: ra,
                    start: sa,
                    sweep: wa,
                    sensor: x,
                    ..
                },
                Layer::Ring {
                    rect: rb,
                    start: sb,
                    sweep: wb,
                    sensor: y,
                    ..
                },
            ) => {
                assert!(near(ra, rb, 800.0, 480.0));
                assert!(
                    (sa - sb).abs() < 0.01 && (wa - wb).abs() < 0.01,
                    "{sa} {sb} {wa} {wb}"
                );
                assert_eq!(x, y);
            }
            (
                Layer::Bar {
                    rect: ra,
                    sensor: x,
                    ..
                },
                Layer::Bar {
                    rect: rb,
                    sensor: y,
                    ..
                },
            ) => {
                assert!(near(ra, rb, 800.0, 480.0));
                assert_eq!(x, y);
            }
            (
                Layer::Sensor {
                    sensor: x,
                    style: sa,
                    ..
                },
                Layer::Sensor {
                    sensor: y,
                    style: sb,
                    ..
                },
            ) => {
                assert_eq!(x, y);
                assert!((sa.size - sb.size).abs() * 480.0 < 1.0);
                assert_eq!(sa.align, sb.align);
            }
            _ => {}
        }
    }
}

#[test]
fn bezel_export_reads_back() {
    let p = all_kinds();
    let out = tmp("bz").join("Alles.bezeltheme");
    let r = de_convert::export_bezel(&p, &out).unwrap();
    assert_eq!(r.counts().2, 0, "{}", r.to_text(true));
    assert_eq!(de_convert::detect(&out), Some(de_convert::Format::Bezel));
    let back = de_convert::import(&out).unwrap();
    let t = &back.package.theme;
    assert_eq!((t.canvas.width, t.canvas.height), (800, 480));
    assert_eq!(kinds(t), kinds(&p.theme), "{}", back.report.to_text(true));
    for (a, b) in p.theme.layers.iter().zip(&t.layers) {
        match (&a.layer, &b.layer) {
            (
                Layer::Ring {
                    rect: ra,
                    start: sa,
                    sweep: wa,
                    ..
                },
                Layer::Ring {
                    rect: rb,
                    start: sb,
                    sweep: wb,
                    ..
                },
            ) => {
                assert!(near(ra, rb, 800.0, 480.0));
                assert!((sa - sb).abs() < 0.01 && (wa - wb).abs() < 0.01);
            }
            (Layer::Image { rect: ra, .. }, Layer::Image { rect: rb, .. }) => {
                assert!(near(ra, rb, 800.0, 480.0));
            }
            (
                Layer::Text {
                    rect: ra, text: x, ..
                },
                Layer::Text {
                    rect: rb, text: y, ..
                },
            ) => {
                // Bezel import places a line in the middle of the frame: same center.
                let mid = |r: &de_theme::model::Rect| (r.y + r.h / 2.0) * 480.0;
                assert!((mid(ra) - mid(rb)).abs() < 1.5 && (ra.x - rb.x).abs() * 800.0 < 1.5);
                assert_eq!(x, y);
            }
            _ => {}
        }
    }
    // Mandatory fields per the bezel: schema 1, orientation, id as a number.
    let f = std::fs::File::open(&out).unwrap();
    let mut z = zip::ZipArchive::new(f).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("theme.json").unwrap(), &mut s).unwrap();
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["schema"], 1);
    assert_eq!(v["orientation"], "landscape");
    assert!(v["elements"][0]["id"].is_u64());
    assert!(z.by_name("assets/bild.png").is_ok());
}

#[test]
fn turing_percent_text_and_units_match_the_original() {
    let d = tmp("turing-units").join("themes").join("Einheiten");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("theme.yaml"),
        r#"---
author: "Test"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
STATS:
  CPU:
    PERCENTAGE:
      TEXT:
        SHOW: True
        X: 10
        Y: 10
  GPU:
    MEMORY_PERCENT:
      TEXT:
        SHOW: True
        X: 200
        Y: 10
    FPS:
      TEXT:
        SHOW: True
        X: 200
        Y: 50
        MIN_SIZE: 6
    TEMPERATURE:
      RADIAL:
        SHOW: True
        X: 300
        Y: 200
        RADIUS: 40
        WIDTH: 10
        ANGLE_START: 0
        ANGLE_END: 270
        CLOCKWISE: False
        SHOW_TEXT: True
  DISK:
    USED:
      PERCENT_TEXT:
        SHOW: True
        X: 10
        Y: 50
      TEXT:
        SHOW: True
        X: 10
        Y: 90
"#,
    )
    .unwrap();
    let i = de_convert::import(&d).unwrap();
    let got: Vec<(String, String, u32)> = i
        .package
        .theme
        .layers
        .iter()
        .filter_map(|l| match &l.layer {
            de_theme::model::Layer::Sensor { sensor, suffix, .. } => {
                Some((sensor.clone(), suffix.clone(), l.fx.pad))
            }
            _ => None,
        })
        .collect();
    // PERCENT_TEXT is the percentage value, TEXT the occupied GB; units and padding to
    // `min_size` characters as in stats.py (MIN_SIZE in the theme applies to texts).
    let s = |a: &str, b: &str, n: u32| (a.to_string(), b.to_string(), n);
    assert_eq!(
        got,
        [
            s("cpu.load", "%", 3),
            s("gpu.vram.load", "%", 3),
            s("game.fps", " FPS", 6),
            s("gpu.temp", "°C", 3),
            s("disk.C.load", "%", 3),
            s("disk.C.used", " G", 5),
        ]
    );
    // Counterclockwise: backwards from the start (0° = 3 o'clock → 90° for us), 90° wide.
    let ring = i
        .package
        .theme
        .layers
        .iter()
        .find_map(|l| match &l.layer {
            de_theme::model::Layer::Ring { start, sweep, .. } => {
                Some((*start, *sweep, l.fx.square))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(ring, (90.0, -90.0, true));
}
