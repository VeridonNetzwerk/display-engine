// SPDX-License-Identifier: GPL-3.0-or-later
//! Bearbeiten von Themes für den Editor: Felder je Ebene, Verschieben, Größe ändern,
//! Reihenfolge, Rückgängig. Alles ohne Oberfläche, damit es sich testen lässt.
//!
//! Positionen zeigt der Editor in Leinwandpixeln, gespeichert werden weiter Anteile (0–1).

use crate::model::{
    Align, Anim, Canvas, ClockFormat, FORMAT, Fx, Layer, LayerEntry, Meta, PropKind, Rect,
    TextStyle, Theme, UserProp, VERSION, ValueFormat, parse_color,
};
use crate::package::{MAX_FILE_BYTES, MAX_LAYERS, MAX_TOTAL_BYTES, Package, safe_name};

/// Art eines Eingabefelds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Number,
    Bool,
    Choice,
    Color,
    Image,
    Video,
    Font,
    Audio,
    /// 3D-Datei (OBJ, STL).
    Model,
}

/// Ein Feld im Eigenschaftenbereich. `value` ist immer Text, so wie er im Feld steht.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub kind: FieldKind,
    pub value: String,
    /// Mögliche Werte bei `Choice` (Rohwerte, die Oberfläche übersetzt sie).
    pub options: Vec<String>,
}

/// Warum eine Eingabe nicht übernommen wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldError {
    /// Keine Zahl.
    Number,
    /// Kein `#rrggbb` oder `#rrggbbaa`.
    Color,
    /// Zahl außerhalb des erlaubten Bereichs.
    Range,
    /// Wert nicht in der Auswahl.
    Choice,
    /// Feld gibt es bei dieser Ebene nicht.
    Unknown,
}

/// Ebenenarten in der Reihenfolge, in der der Editor sie anbietet.
pub const LAYER_KINDS: [&str; 9] = [
    "rect", "image", "video", "text", "sensor", "bar", "ring", "graph", "clock",
];

const ALIGNS: [&str; 3] = ["left", "center", "right"];
const VALUE_FORMATS: [&str; 9] = [
    "value_unit",
    "value",
    "mb",
    "gb",
    "ghz",
    "kb_s",
    "mb_s",
    "value_2",
    "gb0",
];
const CLOCK_FORMATS: [&str; 15] = [
    "time",
    "time_seconds",
    "date_long",
    "date_short",
    "date_iso",
    "weekday",
    "weekday_short",
    "weekday_short_en",
    "year",
    "month",
    "day",
    "hour",
    "hour12",
    "minute",
    "second",
];

/// Kleinste Ebene in Pixeln.
use crate::arrange::MIN_PX;

pub fn kind_of(l: &Layer) -> &'static str {
    match l {
        Layer::Rect { .. } => "rect",
        Layer::Image { .. } => "image",
        Layer::Video { .. } => "video",
        Layer::Text { .. } => "text",
        Layer::Sensor { .. } => "sensor",
        Layer::Bar { .. } => "bar",
        Layer::Ring { .. } => "ring",
        Layer::Graph { .. } => "graph",
        Layer::Clock { .. } => "clock",
        Layer::Cover { .. } => "cover",
        Layer::Visualizer { .. } => "visualizer",
        Layer::Particles { .. } => "particles",
        Layer::Model { .. } => "model",
    }
}

pub fn rect_of(l: &Layer) -> Rect {
    match l {
        Layer::Rect { rect, .. }
        | Layer::Image { rect, .. }
        | Layer::Video { rect, .. }
        | Layer::Text { rect, .. }
        | Layer::Sensor { rect, .. }
        | Layer::Bar { rect, .. }
        | Layer::Ring { rect, .. }
        | Layer::Graph { rect, .. }
        | Layer::Clock { rect, .. }
        | Layer::Cover { rect, .. }
        | Layer::Visualizer { rect, .. }
        | Layer::Particles { rect, .. }
        | Layer::Model { rect, .. } => *rect,
    }
}

pub fn rect_mut(l: &mut Layer) -> &mut Rect {
    match l {
        Layer::Rect { rect, .. }
        | Layer::Image { rect, .. }
        | Layer::Video { rect, .. }
        | Layer::Text { rect, .. }
        | Layer::Sensor { rect, .. }
        | Layer::Bar { rect, .. }
        | Layer::Ring { rect, .. }
        | Layer::Graph { rect, .. }
        | Layer::Clock { rect, .. }
        | Layer::Cover { rect, .. }
        | Layer::Visualizer { rect, .. }
        | Layer::Particles { rect, .. }
        | Layer::Model { rect, .. } => rect,
    }
}

fn style_of(l: &Layer) -> Option<&TextStyle> {
    match l {
        Layer::Text { style, .. } | Layer::Sensor { style, .. } | Layer::Clock { style, .. } => {
            Some(style)
        }
        _ => None,
    }
}

fn style_mut(l: &mut Layer) -> Option<&mut TextStyle> {
    match l {
        Layer::Text { style, .. } | Layer::Sensor { style, .. } | Layer::Clock { style, .. } => {
            Some(style)
        }
        _ => None,
    }
}

/// Kurzer Inhalt für die Ebenenliste (Text, Sensorname, Bilddatei, Uhrmuster).
pub fn layer_detail(l: &Layer) -> String {
    match l {
        Layer::Rect { color, .. } => color.clone(),
        Layer::Image { src, .. } | Layer::Video { src, .. } => {
            src.trim_start_matches("assets/").to_string()
        }
        Layer::Text { text, .. } => text.clone(),
        Layer::Sensor { sensor, .. }
        | Layer::Bar { sensor, .. }
        | Layer::Ring { sensor, .. }
        | Layer::Graph { sensor, .. } => sensor.clone(),
        Layer::Clock { format, .. } => clock_name(*format).to_string(),
        Layer::Cover { .. } => String::new(),
        Layer::Visualizer { color, .. } => color.clone(),
        Layer::Particles { effect, .. } => effect.clone(),
        Layer::Model { src, .. } => src
            .trim_start_matches("assets/")
            .trim_start_matches(crate::mesh::BUILTIN)
            .to_string(),
    }
}

/// Leeres Theme in der Größe des Displays.
pub fn blank(width: u32, height: u32, name: &str) -> Theme {
    Theme {
        format: FORMAT.into(),
        version: VERSION,
        meta: Meta {
            name: name.into(),
            ..Meta::default()
        },
        canvas: Canvas {
            width: width.clamp(16, 4096),
            height: height.clamp(16, 4096),
            background: "#0c0d18".into(),
            refresh_ms: 1000,
            duration: 4.0,
        },
        layers: Vec::new(),
        properties: Vec::new(),
        audio: None,
    }
}

fn style(size: f32, align: Align) -> TextStyle {
    TextStyle {
        font: "Segoe UI".into(),
        bold: false,
        size,
        color: "#ffffff".into(),
        align,
        gdi: false,
        gradient: String::new(),
        gradient_dir: 0,
    }
}

/// Neue Ebene einer Art, mittig auf der Leinwand. `None` bei unbekannter Art.
/// Bilder brauchen eine Datei und werden über [`add_image`] angelegt.
pub fn new_layer(kind: &str, canvas: &Canvas) -> Option<Layer> {
    // Ungefähr quadratisch auf breiten wie hohen Leinwänden.
    let aspect = canvas.width as f32 / canvas.height.max(1) as f32;
    let (w, h) = if aspect >= 1.0 {
        (0.3 / aspect.max(1.0) * 1.5, 0.45)
    } else {
        (0.45, 0.3 * aspect * 1.5)
    };
    let centered = |w: f32, h: f32| Rect {
        x: (1.0 - w) / 2.0,
        y: (1.0 - h) / 2.0,
        w,
        h,
    };
    let text_rect = centered(0.4_f32.min(w * 2.0), 0.2_f32.min(h));
    let text_size = text_rect.h * 0.7;
    Some(match kind {
        "rect" => Layer::Rect {
            rect: centered(w, h),
            color: "#6d5bff".into(),
            radius: 0.03,
        },
        "text" => Layer::Text {
            rect: text_rect,
            text: "Text".into(),
            style: style(text_size, Align::Center),
        },
        "sensor" => Layer::Sensor {
            rect: text_rect,
            sensor: "cpu.load".into(),
            format: ValueFormat::ValueUnit,
            prefix: String::new(),
            suffix: String::new(),
            style: style(text_size, Align::Center),
        },
        "bar" => Layer::Bar {
            rect: centered(0.4_f32.min(w * 2.0), 0.06),
            sensor: "cpu.load".into(),
            min: 0.0,
            max: 100.0,
            color: "#6d5bff".into(),
            background: "#ffffff22".into(),
            radius: 0.03,
            vertical: false,
        },
        "ring" => Layer::Ring {
            rect: centered(w, h),
            sensor: "cpu.load".into(),
            min: 0.0,
            max: 100.0,
            color: "#22d3ee".into(),
            background: "#ffffff22".into(),
            thickness: 0.05,
            start: -135.0,
            sweep: 270.0,
        },
        "graph" => Layer::Graph {
            rect: centered(0.4_f32.min(w * 2.0), 0.25_f32.min(h)),
            sensor: "cpu.load".into(),
            min: 0.0,
            max: 100.0,
            color: "#22d3ee".into(),
            points: 60,
        },
        "clock" => Layer::Clock {
            rect: text_rect,
            format: ClockFormat::Time,
            style: style(text_size, Align::Center),
        },
        "model" => {
            let side = (h * 2.0).min(0.7).min(w * aspect * 1.5);
            Layer::Model {
                rect: centered(side / aspect, side),
                src: format!("{}cube", crate::mesh::BUILTIN),
                color: "#6d5bff".into(),
                rx: 20.0,
                ry: 30.0,
                rz: 0.0,
                spin: 8.0,
                wire: false,
            }
        }
        "cover" => {
            let side = h.min(w * aspect);
            Layer::Cover {
                rect: centered(side / aspect, side),
                radius: 0.04,
            }
        }
        "rain" | "snow" | "leaves" => Layer::Particles {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            effect: kind.into(),
            color: match kind {
                "rain" => "#9cc4ffaa",
                "snow" => "#ffffffdd",
                _ => "#d9822bee",
            }
            .into(),
            amount: match kind {
                "rain" => 90,
                "snow" => 60,
                _ => 24,
            },
            speed: 100,
            size: 100,
        },
        "visualizer" => Layer::Visualizer {
            rect: centered(0.6, 0.25_f32.min(h)),
            color: "#22d3ee".into(),
            bars: 24,
            response: String::new(),
        },
        _ => return None,
    })
}

/// Anzeige, die nur bei stummem Mikrofon erscheint: rote Fläche mit Text.
pub fn mic_indicator(canvas: &Canvas) -> Vec<LayerEntry> {
    let h = 0.14;
    let w = (h * canvas.height as f32 / canvas.width.max(1) as f32 * 4.0).min(0.9);
    let rect = Rect {
        x: 0.98 - w,
        y: 0.04,
        w,
        h,
    };
    let text = Rect {
        y: rect.y + h * 0.15,
        h: h * 0.7,
        ..rect
    };
    [
        Layer::Rect {
            rect,
            color: "#dc2626".into(),
            radius: h / 2.0,
        },
        Layer::Text {
            rect: text,
            text: "{mic.state}".into(),
            style: style(h * 0.5, Align::Center),
        },
    ]
    .into_iter()
    .map(|l| {
        let mut e: LayerEntry = l.into();
        e.fx.show_if = "mic.muted".into();
        e
    })
    .collect()
}

/// Ein Uhr-Teil als eigene Ebene.
fn clock_part(rect: Rect, format: ClockFormat, mut s: TextStyle, bold: bool) -> Layer {
    s.bold = bold;
    Layer::Clock {
        rect,
        format,
        style: s,
    }
}

/// Getrennte Uhr: Stunde, blinkender Doppelpunkt und Minute als einzelne Ebenen, die man
/// frei verschieben und färben kann. `stacked`: Stunde über Minute statt nebeneinander.
pub fn split_clock(canvas: &Canvas, stacked: bool) -> Vec<LayerEntry> {
    let (cw, ch) = (canvas.width as f32, canvas.height.max(1) as f32);
    // Breite zweier fetter Ziffern je Schriftgröße
    const PAIR: f32 = 1.3;
    if stacked {
        let size = 0.42_f32.min(0.8 * cw / (PAIR * ch));
        let (w, h) = (PAIR * size * ch / cw, size * 1.1);
        let at = |y: f32| Rect {
            x: (1.0 - w) / 2.0,
            y,
            w,
            h,
        };
        let mut minute = style(size, Align::Center);
        minute.color = "#22d3ee".into();
        return vec![
            clock_part(
                at(0.5 - h),
                ClockFormat::Hour,
                style(size, Align::Center),
                true,
            )
            .into(),
            clock_part(at(0.5), ClockFormat::Minute, minute, true).into(),
        ];
    }
    let size = 0.6_f32.min(0.9 * cw / (PAIR * 2.3 * ch));
    let (w, h) = (PAIR * size * ch / cw, size * 1.2);
    let gap = w * 0.3;
    let y = (1.0 - h) / 2.0;
    let at = |x: f32, w: f32| Rect { x, y, w, h };
    let left = 0.5 - gap / 2.0 - w;
    let mut colon: LayerEntry = Layer::Text {
        rect: at(0.5 - gap / 2.0, gap),
        text: ":".into(),
        style: style(size, Align::Center),
    }
    .into();
    colon.fx.anim = Anim::Blink;
    colon.fx.period = 2.0;
    vec![
        clock_part(
            at(left, w),
            ClockFormat::Hour,
            style(size, Align::Right),
            true,
        )
        .into(),
        colon,
        clock_part(
            at(0.5 + gap / 2.0, w),
            ClockFormat::Minute,
            style(size, Align::Left),
            true,
        )
        .into(),
    ]
}

/// Datumsblock: großer Tag, daneben Wochentag und Datum als eigene Ebenen.
pub fn date_block(canvas: &Canvas) -> Vec<LayerEntry> {
    let (cw, ch) = (canvas.width as f32, canvas.height.max(1) as f32);
    let size = 0.4_f32.min(0.9 * cw / (5.5 * ch));
    let day_w = 1.3 * size * ch / cw;
    let side_w = 4.0 * size * ch / cw;
    let x = 0.5 - (day_w + side_w) / 2.0;
    let y = 0.5 - size * 0.6;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect { x, y, w, h };
    let tx = x + day_w + side_w * 0.04;
    let mut small = style(size * 0.4, Align::Left);
    small.color = "#ffffffb0".into();
    vec![
        clock_part(
            at(x, y, day_w, size * 1.2),
            ClockFormat::Day,
            style(size, Align::Right),
            true,
        )
        .into(),
        clock_part(
            at(tx, y + size * 0.14, side_w, size * 0.52),
            ClockFormat::Weekday,
            style(size * 0.4, Align::Left),
            true,
        )
        .into(),
        clock_part(
            at(tx, y + size * 0.62, side_w, size * 0.52),
            ClockFormat::DateShort,
            small,
            false,
        )
        .into(),
    ]
}

/// Fertiger Musik-Player aus Cover, Titel, Künstler, Zeit und Fortschrittsbalken.
pub fn music_player(canvas: &Canvas) -> Vec<LayerEntry> {
    let (cw, ch) = (canvas.width as f32, canvas.height.max(1) as f32);
    let at = |x: f32, y: f32, w: f32, h: f32| Rect { x, y, w, h };
    // Breit: Cover links, Texte daneben. Hoch: Cover oben, Texte darunter.
    let (cover, x, w, y, line, align) = if cw >= ch {
        let h = 0.7_f32.min(0.4 * cw / ch);
        let cover_w = h * ch / cw;
        let x = 0.05 + cover_w + 0.04;
        (
            at(0.05, (1.0 - h) / 2.0, cover_w, h),
            x,
            0.95 - x,
            (1.0 - h) / 2.0,
            h / 5.0,
            Align::Left,
        )
    } else {
        let w = 0.8;
        let h = (w * cw / ch).min(0.5);
        let cover_w = h * ch / cw;
        (
            at((1.0 - cover_w) / 2.0, 0.08, cover_w, h),
            0.08,
            0.84,
            0.08 + h + 0.04,
            0.07,
            Align::Center,
        )
    };
    let text = |row: f32, share: f32, content: &str, bold: bool, color: &str| {
        let mut s = style(line * share * 0.7, align);
        s.bold = bold;
        s.color = color.into();
        Layer::Text {
            rect: at(x, y + line * row, w, line * share),
            text: content.into(),
            style: s,
        }
    };
    let mut out: Vec<LayerEntry> = [
        Layer::Cover {
            rect: cover,
            radius: 0.04,
        },
        text(0.2, 1.4, "{media.title}", true, "#ffffff"),
        text(1.6, 1.0, "{media.artist}", false, "#ffffffb0"),
        text(
            3.0,
            0.9,
            "{media.position} / {media.duration}",
            false,
            "#ffffff80",
        ),
        Layer::Bar {
            rect: at(x, y + line * 4.3, w, line * 0.3),
            sensor: "media.progress".into(),
            min: 0.0,
            max: 100.0,
            color: "#22d3ee".into(),
            background: "#ffffff22".into(),
            radius: line * 0.15,
            vertical: false,
        },
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    if let Some(bar) = out.last_mut() {
        bar.fx.color_from = crate::model::COVER_COLOR.into();
    }
    out
}

/// Bild als Ebene hinzufügen. Die Datei kommt ins Theme (`assets/…`).
/// Gibt den Index der neuen Ebene zurück.
pub fn add_image(pkg: &mut Package, file_name: &str, bytes: Vec<u8>) -> Result<usize, String> {
    if pkg.theme.layers.len() >= MAX_LAYERS {
        return Err("layers".into());
    }
    let src = import_asset(pkg, file_name, bytes)?;
    add_image_layer(pkg, &src)
}

/// Neue Bildebene für eine Datei, die schon im Theme liegt (`assets/…`).
pub fn add_image_layer(pkg: &mut Package, src: &str) -> Result<usize, String> {
    if pkg.theme.layers.len() >= MAX_LAYERS {
        return Err("layers".into());
    }
    let Some(bytes) = pkg.assets.get(src) else {
        return Err("missing".into());
    };
    let (cw, ch) = (
        pkg.theme.canvas.width as f32,
        pkg.theme.canvas.height as f32,
    );
    // Seitenverhältnis des Bildes übernehmen, höchstens halbe Leinwand.
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok());
    let Some((iw, ih)) = dims else {
        return Err("image".into());
    };
    let (iw, ih) = (iw.max(1) as f32, ih.max(1) as f32);
    let scale = (cw * 0.5 / iw).min(ch * 0.5 / ih);
    let (w, h) = (iw * scale / cw, ih * scale / ch);
    pkg.theme.layers.push(
        (Layer::Image {
            rect: Rect {
                x: (1.0 - w) / 2.0,
                y: (1.0 - h) / 2.0,
                w,
                h,
            },
            src: src.to_string(),
            cover: false,
        })
        .into(),
    );
    Ok(pkg.theme.layers.len() - 1)
}

/// Bilder heißen nach ihrem Inhalt: Fremde Themes speichern z. B. ein PNG unter „bild.jpg“, das
/// lehnt der Freigabe-Server ab. `None`: kein Bild oder die Endung stimmt schon.
fn image_ext(bytes: &[u8], ext: &str) -> Option<String> {
    let now = ext.trim_start_matches('.').to_ascii_lowercase();
    let is = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'B', b'M', ..] if matches!(now.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") => {
            "bmp"
        }
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "webp",
        _ => return None,
    };
    let same = now == is || (is == "jpg" && now == "jpeg");
    (!same).then(|| format!(".{is}"))
}

/// Legt eine Datei unter einem sicheren, freien Namen in `assets/` ab.
/// Gleiche Datei unter gleichem Namen wird nicht doppelt abgelegt.
/// Neue Ebene mit einem eigenen 3D-Objekt (die Datei wandert ins Theme).
pub fn add_model(pkg: &mut Package, file_name: &str, bytes: Vec<u8>) -> Result<usize, String> {
    if pkg.theme.layers.len() >= crate::package::MAX_LAYERS {
        return Err("layers".into());
    }
    let asset = import_asset(pkg, file_name, bytes)?;
    let Some(Layer::Model {
        rect,
        color,
        rx,
        ry,
        rz,
        wire,
        ..
    }) = new_layer("model", &pkg.theme.canvas)
    else {
        return Err("layers".into());
    };
    pkg.theme.layers.push(
        Layer::Model {
            rect,
            src: asset,
            color,
            rx,
            ry,
            rz,
            spin: 0.0,
            wire,
        }
        .into(),
    );
    Ok(pkg.theme.layers.len() - 1)
}

pub fn import_asset(pkg: &mut Package, file_name: &str, bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("size".into());
    }
    let total: u64 = pkg.assets.values().map(|v| v.len() as u64).sum();
    if total + bytes.len() as u64 > MAX_TOTAL_BYTES {
        return Err("size".into());
    }
    let clean: String = file_name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim_start_matches('.').replace("..", "_");
    let clean = if clean.is_empty() {
        "datei".to_string()
    } else {
        clean.chars().take(100).collect()
    };
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (clean.clone(), String::new()),
    };
    let ext = image_ext(&bytes, &ext).unwrap_or(ext);
    for n in 1..1000 {
        let name = if n == 1 {
            format!("assets/{stem}{ext}")
        } else {
            format!("assets/{stem}-{n}{ext}")
        };
        if !safe_name(&name) {
            return Err("name".into());
        }
        match pkg.assets.get(&name) {
            Some(existing) if *existing == bytes => return Ok(name),
            Some(_) => continue,
            None => {
                pkg.assets.insert(name.clone(), bytes);
                return Ok(name);
            }
        }
    }
    Err("name".into())
}

/// Wie oft jede Datei des Themes benutzt wird (Bilder, Videos, Schriften, Musik).
/// Dateien, die nicht vorkommen, benutzt niemand.
pub fn asset_uses(pkg: &Package) -> std::collections::HashMap<String, usize> {
    let mut uses = std::collections::HashMap::new();
    let mut add = |s: &str| {
        if pkg.assets.contains_key(s) {
            *uses.entry(s.to_string()).or_insert(0) += 1;
        }
    };
    for l in &pkg.theme.layers {
        match &**l {
            Layer::Image { src, .. } => add(src),
            Layer::Video { src, poster, .. } => {
                add(src);
                if let Some(p) = poster {
                    add(p);
                }
            }
            _ => {}
        }
        if let Some(s) = style_of(l) {
            add(&s.font);
        }
    }
    if let Some(a) = &pkg.theme.audio {
        add(&a.src);
    }
    uses
}

/// Entfernt Dateien, die keine Ebene mehr benutzt (vor dem Speichern).
pub fn prune_assets(pkg: &mut Package) {
    let used = asset_uses(pkg);
    pkg.assets.retain(|k, _| used.contains_key(k));
}

/// Oberste Ebene unter dem Punkt (Leinwandanteile). Später gezeichnete Ebenen liegen oben.
pub fn layer_at(theme: &Theme, fx: f32, fy: f32) -> Option<usize> {
    theme.layers.iter().enumerate().rev().find_map(|(i, l)| {
        let r = rect_of(l);
        (fx >= r.x && fx <= r.x + r.w && fy >= r.y && fy <= r.y + r.h).then_some(i)
    })
}

/// Schriftgröße der Ebene (Anteil der Leinwandhöhe), falls sie Schrift hat.
pub fn font_size(l: &Layer) -> Option<f32> {
    style_of(l).map(|s| s.size)
}

pub fn set_font_size(l: &mut Layer, size: f32) {
    if let Some(s) = style_mut(l) {
        s.size = size;
    }
}

/// Abstand in Pixeln, ab dem an Leinwandränder und -mitte eingerastet wird.
pub const SNAP_PX: f32 = 8.0;

fn snap(pos: f32, size: f32, extent: f32, on: bool) -> f32 {
    // Ganze Pixel, damit Ränder scharf bleiben.
    let px = (pos * extent).round();
    if !on {
        return px / extent;
    }
    let s = size * extent;
    let targets = [(px, 0.0), (px + s, extent), (px + s / 2.0, extent / 2.0)];
    for (edge, target) in targets {
        if (edge - target).abs() <= SNAP_PX {
            return (px + target - edge) / extent;
        }
    }
    px / extent
}

/// Verschiebt `base` um `dx`, `dy` (Leinwandanteile). Rastet an Rändern und Mitte ein und
/// lässt immer ein Stück der Ebene auf der Leinwand.
pub fn moved(base: Rect, dx: f32, dy: f32, canvas: &Canvas, snapping: bool) -> Rect {
    let (cw, ch) = (canvas.width as f32, canvas.height as f32);
    let keep_x = (MIN_PX / cw).min(base.w);
    let keep_y = (MIN_PX / ch).min(base.h);
    let x = (base.x + dx).clamp(keep_x - base.w, 1.0 - keep_x);
    let y = (base.y + dy).clamp(keep_y - base.h, 1.0 - keep_y);
    Rect {
        x: snap(x, base.w, cw, snapping),
        y: snap(y, base.h, ch, snapping),
        w: base.w,
        h: base.h,
    }
}

/// Ändert die Größe von `base` an der unteren rechten Ecke.
pub fn resized(base: Rect, dw: f32, dh: f32, canvas: &Canvas, snapping: bool) -> Rect {
    let (cw, ch) = (canvas.width as f32, canvas.height as f32);
    let mut w = (base.w + dw).max(MIN_PX / cw);
    let mut h = (base.h + dh).max(MIN_PX / ch);
    // Rechte und untere Kante an Leinwandrand oder -mitte einrasten.
    for (v, pos, extent) in [(&mut w, base.x, cw), (&mut h, base.y, ch)] {
        let edge = ((pos + *v) * extent).round();
        let mut out = edge;
        if snapping {
            for target in [extent, extent / 2.0] {
                if (edge - target).abs() <= SNAP_PX {
                    out = target;
                    break;
                }
            }
        }
        *v = (out / extent - pos).max(MIN_PX / extent);
    }
    Rect {
        x: base.x,
        y: base.y,
        w,
        h,
    }
}

/// Verschiebt Ebene `i` in der Zeichenreihenfolge (`up` = weiter nach oben/vorne).
/// Gibt den neuen Index zurück.
pub fn reorder(theme: &mut Theme, i: usize, up: bool) -> usize {
    let n = theme.layers.len();
    if i >= n {
        return i;
    }
    let j = if up {
        (i + 1).min(n - 1)
    } else {
        i.saturating_sub(1)
    };
    theme.layers.swap(i, j);
    j
}

/// Kopie von Ebene `i`, etwas versetzt, direkt darüber. Gibt den neuen Index zurück.
pub fn duplicate(theme: &mut Theme, i: usize) -> Option<usize> {
    if theme.layers.len() >= MAX_LAYERS {
        return None;
    }
    let mut l = theme.layers.get(i)?.clone();
    let (cw, ch) = (theme.canvas.width as f32, theme.canvas.height as f32);
    let r = rect_mut(&mut l);
    r.x = (r.x + 16.0 / cw).min(1.0 - r.w.min(0.5));
    r.y = (r.y + 16.0 / ch).min(1.0 - r.h.min(0.5));
    theme.layers.insert(i + 1, l);
    Some(i + 1)
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn px(v: f32, extent: u32) -> String {
    fmt_num((v * extent as f32).round() as f64)
}

fn field(key: &'static str, kind: FieldKind, value: impl Into<String>) -> Field {
    Field {
        key,
        kind,
        value: value.into(),
        options: Vec::new(),
    }
}

fn choice(key: &'static str, value: &str, options: &[&str]) -> Field {
    Field {
        key,
        kind: FieldKind::Choice,
        value: value.into(),
        options: options.iter().map(|s| s.to_string()).collect(),
    }
}

fn bool_s(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

fn align_name(a: Align) -> &'static str {
    match a {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

fn clock_name(f: ClockFormat) -> &'static str {
    match f {
        ClockFormat::Time => "time",
        ClockFormat::TimeSeconds => "time_seconds",
        ClockFormat::DateLong => "date_long",
        ClockFormat::DateShort => "date_short",
        ClockFormat::Weekday => "weekday",
        ClockFormat::DateIso => "date_iso",
        ClockFormat::WeekdayShort => "weekday_short",
        ClockFormat::WeekdayShortEn => "weekday_short_en",
        ClockFormat::Year => "year",
        ClockFormat::Month => "month",
        ClockFormat::Day => "day",
        ClockFormat::Hour => "hour",
        ClockFormat::Minute => "minute",
        ClockFormat::Hour12 => "hour12",
        ClockFormat::Second => "second",
    }
}

/// Stichwörter aus einer Eingabe („anime, neon“): höchstens 12, je 30 Zeichen, ohne doppelte.
pub fn parse_tags(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in input.split([',', ';']) {
        let t: String = t.trim().chars().take(30).collect();
        let t = t.trim().to_string();
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out.truncate(12);
    out
}

/// Felder für die Leinwand (keine Ebene gewählt).
pub fn canvas_fields(theme: &Theme) -> Vec<Field> {
    let c = &theme.canvas;
    vec![
        field("name", FieldKind::Text, theme.meta.name.clone()),
        field("author", FieldKind::Text, theme.meta.author.clone()),
        field("license", FieldKind::Text, theme.meta.license.clone()),
        field("tags", FieldKind::Text, theme.meta.tags.join(", ")),
        field("width", FieldKind::Number, c.width.to_string()),
        field("height", FieldKind::Number, c.height.to_string()),
        field("canvas_bg", FieldKind::Color, c.background.clone()),
        field("refresh", FieldKind::Number, c.refresh_ms.to_string()),
        field(
            "audio",
            FieldKind::Audio,
            theme
                .audio
                .as_ref()
                .map(|a| a.src.clone())
                .unwrap_or_default(),
        ),
        field(
            "audio_volume",
            FieldKind::Number,
            theme
                .audio
                .as_ref()
                .map_or(100, |a| (a.volume * 100.0).round() as i32)
                .to_string(),
        ),
    ]
}

/// Felder für eine Ebene. `sensors` sind die Sensoren, die der Editor anbietet; ein Sensor
/// der Ebene, den dieser PC nicht hat, bleibt trotzdem wählbar.
pub fn layer_fields(l: &Layer, canvas: &Canvas, sensors: &[String]) -> Vec<Field> {
    let (cw, ch) = (canvas.width, canvas.height);
    let r = rect_of(l);
    let mut f = vec![
        field("x", FieldKind::Number, px(r.x, cw)),
        field("y", FieldKind::Number, px(r.y, ch)),
        field("w", FieldKind::Number, px(r.w, cw)),
        field("h", FieldKind::Number, px(r.h, ch)),
    ];
    let sensor_field = |s: &str| {
        let mut opts: Vec<String> = sensors.to_vec();
        if !opts.iter().any(|o| o == s) {
            opts.insert(0, s.to_string());
        }
        Field {
            key: "sensor",
            kind: FieldKind::Choice,
            value: s.into(),
            options: opts,
        }
    };
    match l {
        Layer::Rect { color, radius, .. } => {
            f.push(field("color", FieldKind::Color, color.clone()));
            f.push(field("radius", FieldKind::Number, px(*radius, ch)));
        }
        Layer::Particles {
            effect,
            color,
            amount,
            speed,
            size,
            ..
        } => {
            f.push(choice("effect", effect, &crate::model::EFFECTS));
            f.push(field("color", FieldKind::Color, color.clone()));
            f.push(field("amount", FieldKind::Number, amount.to_string()));
            f.push(field("speed", FieldKind::Number, speed.to_string()));
            f.push(field("size", FieldKind::Number, size.to_string()));
        }
        Layer::Visualizer {
            color,
            bars,
            response,
            ..
        } => {
            let shown = if response.is_empty() {
                "eq_auto".to_string()
            } else {
                format!("eq_{response}")
            };
            f.push(choice("response", &shown, &crate::model::RESPONSES));
            f.push(field("color", FieldKind::Color, color.clone()));
            f.push(field("bars", FieldKind::Number, bars.to_string()));
        }
        Layer::Cover { radius, .. } => {
            f.push(field("radius", FieldKind::Number, px(*radius, ch)));
        }
        Layer::Model {
            src,
            color,
            rx,
            ry,
            rz,
            spin,
            wire,
            ..
        } => {
            let shape = src.strip_prefix(crate::mesh::BUILTIN);
            let mut shapes: Vec<&str> = crate::mesh::SHAPES.to_vec();
            if shape.is_none() {
                shapes.push("file");
            }
            f.push(choice("shape", shape.unwrap_or("file"), &shapes));
            f.push(field(
                "src",
                FieldKind::Model,
                if shape.is_some() {
                    String::new()
                } else {
                    src.clone()
                },
            ));
            f.push(field("color", FieldKind::Color, color.clone()));
            for (key, v) in [("rx", rx), ("ry", ry), ("rz", rz), ("spin", spin)] {
                f.push(field(
                    key,
                    FieldKind::Number,
                    format!("{}", (v * 10.0).round() / 10.0),
                ));
            }
            f.push(field("wire", FieldKind::Bool, bool_s(*wire)));
        }
        Layer::Image { src, cover, .. } => {
            f.push(field("src", FieldKind::Image, src.clone()));
            f.push(field("cover", FieldKind::Bool, bool_s(*cover)));
        }
        Layer::Video { src, cover, .. } => {
            f.push(field("src", FieldKind::Video, src.clone()));
            f.push(field("cover", FieldKind::Bool, bool_s(*cover)));
        }
        Layer::Text { text, .. } => {
            f.push(field("text", FieldKind::Text, text.clone()));
        }
        Layer::Sensor {
            sensor,
            format,
            prefix,
            suffix,
            ..
        } => {
            f.push(sensor_field(sensor));
            f.push(choice("format", format.key(), &VALUE_FORMATS));
            f.push(field("prefix", FieldKind::Text, prefix.clone()));
            f.push(field("suffix", FieldKind::Text, suffix.clone()));
        }
        Layer::Bar {
            sensor,
            min,
            max,
            color,
            background,
            radius,
            vertical,
            ..
        } => {
            f.push(sensor_field(sensor));
            f.push(field("min", FieldKind::Number, fmt_num(*min)));
            f.push(field("max", FieldKind::Number, fmt_num(*max)));
            f.push(field("color", FieldKind::Color, color.clone()));
            f.push(field("background", FieldKind::Color, background.clone()));
            f.push(field("radius", FieldKind::Number, px(*radius, ch)));
            f.push(field("vertical", FieldKind::Bool, bool_s(*vertical)));
        }
        Layer::Ring {
            sensor,
            min,
            max,
            color,
            background,
            thickness,
            start,
            sweep,
            ..
        } => {
            f.push(sensor_field(sensor));
            f.push(field("min", FieldKind::Number, fmt_num(*min)));
            f.push(field("max", FieldKind::Number, fmt_num(*max)));
            f.push(field("color", FieldKind::Color, color.clone()));
            f.push(field("background", FieldKind::Color, background.clone()));
            f.push(field("thickness", FieldKind::Number, px(*thickness, ch)));
            f.push(field("start", FieldKind::Number, fmt_num(*start as f64)));
            f.push(field("sweep", FieldKind::Number, fmt_num(*sweep as f64)));
        }
        Layer::Graph {
            sensor,
            min,
            max,
            color,
            points,
            ..
        } => {
            f.push(sensor_field(sensor));
            f.push(field("min", FieldKind::Number, fmt_num(*min)));
            f.push(field("max", FieldKind::Number, fmt_num(*max)));
            f.push(field("color", FieldKind::Color, color.clone()));
            f.push(field("points", FieldKind::Number, points.to_string()));
        }
        Layer::Clock { format, .. } => {
            f.push(choice("clock", clock_name(*format), &CLOCK_FORMATS));
        }
    }
    if let Some(s) = style_of(l) {
        f.push(field("font", FieldKind::Font, s.font.clone()));
        f.push(field("bold", FieldKind::Bool, bool_s(s.bold)));
        f.push(field("size", FieldKind::Number, px(s.size, ch)));
        f.push(field("text_color", FieldKind::Color, s.color.clone()));
        f.push(choice("align", align_name(s.align), &ALIGNS));
        f.push(field("gradient", FieldKind::Color, s.gradient.clone()));
        if !s.gradient.is_empty() {
            let dir = GRADIENT_DIRS[usize::from(s.gradient_dir.min(3))];
            f.push(choice("gradient_dir", dir, &GRADIENT_DIRS));
        }
    }
    f
}

/// Richtungen des Schriftverlaufs, in der Reihenfolge von `TextStyle::gradient_dir`.
const GRADIENT_DIRS: [&str; 4] = ["grad_h", "grad_v", "grad_d1", "grad_d2"];

/// Farbe, die auch leer sein darf („-“ oder nichts: keine Farbe).
fn opt_col(v: &str) -> Result<String, FieldError> {
    match v.trim() {
        "" | "-" => Ok(String::new()),
        v => col(v),
    }
}

fn num(v: &str) -> Result<f64, FieldError> {
    let v = v.trim().replace(',', ".");
    let n: f64 = v.parse().map_err(|_| FieldError::Number)?;
    if n.is_finite() {
        Ok(n)
    } else {
        Err(FieldError::Number)
    }
}

fn ranged(v: &str, lo: f64, hi: f64) -> Result<f64, FieldError> {
    let n = num(v)?;
    if (lo..=hi).contains(&n) {
        Ok(n)
    } else {
        Err(FieldError::Range)
    }
}

fn col(v: &str) -> Result<String, FieldError> {
    let v = v.trim();
    let v = if v.starts_with('#') {
        v.to_string()
    } else {
        format!("#{v}")
    };
    parse_color(&v)
        .map(|_| v.to_lowercase())
        .ok_or(FieldError::Color)
}

fn boolean(v: &str) -> bool {
    matches!(v, "true" | "1" | "ja" | "yes")
}

/// Übernimmt eine Eingabe. Bei `Err` bleibt das Theme unverändert.
pub fn set_field(
    theme: &mut Theme,
    sel: Option<usize>,
    key: &str,
    value: &str,
) -> Result<(), FieldError> {
    let (cw, ch) = (theme.canvas.width as f64, theme.canvas.height as f64);
    let Some(i) = sel else {
        let c = &mut theme.canvas;
        match key {
            "name" => theme.meta.name = value.into(),
            "author" => theme.meta.author = value.into(),
            "license" => theme.meta.license = value.trim().into(),
            "tags" => theme.meta.tags = parse_tags(value),
            "display" => {
                let v = value.trim();
                if v.is_empty() || v == NO_LINK {
                    theme.meta.display.clear();
                } else if v.len() <= 64
                    && v.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                {
                    theme.meta.display = v.into();
                } else {
                    return Err(FieldError::Choice);
                }
            }
            "width" => c.width = ranged(value, 16.0, 4096.0)?.round() as u32,
            "height" => c.height = ranged(value, 16.0, 4096.0)?.round() as u32,
            "canvas_bg" => c.background = col(value)?,
            "refresh" => c.refresh_ms = ranged(value, 100.0, 60_000.0)?.round() as u32,
            "audio" => {
                let v = value.trim();
                if v.is_empty() || v == NO_LINK {
                    theme.audio = None;
                } else if v.starts_with("assets/") && crate::package::is_audio_name(v) {
                    let volume = theme.audio.as_ref().map_or(1.0, |a| a.volume);
                    theme.audio = Some(crate::model::ThemeAudio {
                        src: v.into(),
                        volume,
                    });
                } else {
                    return Err(FieldError::Choice);
                }
            }
            "audio_volume" => {
                let v = ranged(value, 0.0, 100.0)? / 100.0;
                if let Some(a) = theme.audio.as_mut() {
                    a.volume = v as f32;
                }
            }
            _ => return Err(FieldError::Unknown),
        }
        return Ok(());
    };
    if let Some(k) = key.strip_prefix("fx_") {
        let props: Vec<(String, &'static str)> = theme
            .properties
            .iter()
            .map(|p| (p.id.clone(), prop_kind_key(&p.kind)))
            .collect();
        let e = theme.layers.get_mut(i).ok_or(FieldError::Unknown)?;
        let is_text = matches!(e.layer, Layer::Text { .. });
        return set_fx(&mut e.fx, is_text, k, value, &props, ch);
    }
    let l = theme.layers.get_mut(i).ok_or(FieldError::Unknown)?;
    // Lage und Größe (Pixel → Anteile)
    match key {
        "x" => {
            rect_mut(l).x = (ranged(value, -4096.0, 8192.0)? / cw) as f32;
            return Ok(());
        }
        "y" => {
            rect_mut(l).y = (ranged(value, -4096.0, 8192.0)? / ch) as f32;
            return Ok(());
        }
        "w" => {
            rect_mut(l).w = (ranged(value, 1.0, 8192.0)? / cw) as f32;
            return Ok(());
        }
        "h" => {
            rect_mut(l).h = (ranged(value, 1.0, 8192.0)? / ch) as f32;
            return Ok(());
        }
        _ => {}
    }
    // Schrift
    if let Some(s) = style_mut(l) {
        match key {
            "font" => {
                let v = value.trim();
                s.font = if v.is_empty() {
                    "Segoe UI".into()
                } else {
                    v.into()
                };
                return Ok(());
            }
            "bold" => {
                s.bold = boolean(value);
                return Ok(());
            }
            "size" => {
                let px = ranged(value, 1.0, 4096.0)?;
                s.size = ((px / ch) as f32).clamp(0.005, 1.0);
                return Ok(());
            }
            "text_color" => {
                s.color = col(value)?;
                return Ok(());
            }
            "gradient" => {
                s.gradient = opt_col(value)?;
                return Ok(());
            }
            "gradient_dir" => {
                let dir = GRADIENT_DIRS.iter().position(|d| *d == value);
                s.gradient_dir = dir.ok_or(FieldError::Choice)? as u8;
                return Ok(());
            }
            "align" => {
                s.align = match value {
                    "left" => Align::Left,
                    "center" => Align::Center,
                    "right" => Align::Right,
                    _ => return Err(FieldError::Choice),
                };
                return Ok(());
            }
            _ => {}
        }
    }
    let height_px =
        |v: &str| -> Result<f32, FieldError> { Ok((ranged(v, 0.0, 4096.0)? / ch) as f32) };
    let sensor_ok = |v: &str| -> Result<String, FieldError> {
        de_sensors::unit_of(v)
            .map(|_| v.to_string())
            .ok_or(FieldError::Choice)
    };
    match (&mut l.layer, key) {
        (Layer::Rect { color, .. }, "color")
        | (Layer::Bar { color, .. }, "color")
        | (Layer::Ring { color, .. }, "color")
        | (Layer::Graph { color, .. }, "color")
        | (Layer::Visualizer { color, .. }, "color")
        | (Layer::Particles { color, .. }, "color")
        | (Layer::Model { color, .. }, "color") => *color = col(value)?,
        (Layer::Model { src, .. }, "shape") => {
            if crate::mesh::SHAPES.contains(&value) {
                *src = format!("{}{value}", crate::mesh::BUILTIN);
            } else if value != "file" {
                return Err(FieldError::Choice);
            }
        }
        (Layer::Model { src, .. }, "src") => {
            if !crate::mesh::is_model_name(value) {
                return Err(FieldError::Choice);
            }
            *src = value.to_string();
        }
        (Layer::Model { rx, .. }, "rx") => *rx = num(value)?.clamp(-3600.0, 3600.0) as f32,
        (Layer::Model { ry, .. }, "ry") => *ry = num(value)?.clamp(-3600.0, 3600.0) as f32,
        (Layer::Model { rz, .. }, "rz") => *rz = num(value)?.clamp(-3600.0, 3600.0) as f32,
        (Layer::Model { spin, .. }, "spin") => *spin = num(value)?.clamp(0.0, 600.0) as f32,
        (Layer::Model { wire, .. }, "wire") => *wire = boolean(value),
        (Layer::Particles { effect, .. }, "effect") => {
            if !crate::model::EFFECTS.contains(&value) {
                return Err(FieldError::Choice);
            }
            *effect = value.into();
        }
        (Layer::Particles { amount, .. }, "amount") => {
            *amount = num(value)?.clamp(1.0, 300.0) as u32
        }
        (Layer::Particles { speed, .. }, "speed") => *speed = num(value)?.clamp(10.0, 400.0) as u32,
        (Layer::Particles { size, .. }, "size") => *size = num(value)?.clamp(25.0, 400.0) as u32,
        (Layer::Visualizer { response, .. }, "response") => {
            let v = value.trim();
            if !crate::model::RESPONSES.contains(&v) {
                return Err(FieldError::Choice);
            }
            *response = match v {
                "eq_auto" => String::new(),
                v => v.trim_start_matches("eq_").to_string(),
            };
        }
        (Layer::Visualizer { bars, .. }, "bars") => {
            *bars = value
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|n| (1..=64).contains(n))
                .ok_or(FieldError::Choice)?
        }
        (Layer::Bar { background, .. }, "background")
        | (Layer::Ring { background, .. }, "background") => *background = col(value)?,
        (Layer::Rect { radius, .. }, "radius")
        | (Layer::Bar { radius, .. }, "radius")
        | (Layer::Cover { radius, .. }, "radius") => *radius = height_px(value)?,
        (Layer::Image { cover, .. }, "cover") | (Layer::Video { cover, .. }, "cover") => {
            *cover = boolean(value)
        }
        (Layer::Video { src, .. }, "src") => {
            if !safe_name(value)
                || !value.starts_with("assets/")
                || !crate::package::is_video_name(value)
            {
                return Err(FieldError::Choice);
            }
            *src = value.into();
        }
        (Layer::Image { src, .. }, "src") => {
            if !safe_name(value) || !value.starts_with("assets/") {
                return Err(FieldError::Choice);
            }
            *src = value.into();
        }
        (Layer::Text { text, .. }, "text") => *text = value.into(),
        (Layer::Sensor { sensor, .. }, "sensor")
        | (Layer::Bar { sensor, .. }, "sensor")
        | (Layer::Ring { sensor, .. }, "sensor")
        | (Layer::Graph { sensor, .. }, "sensor") => *sensor = sensor_ok(value)?,
        (Layer::Sensor { format, .. }, "format") => {
            *format = ValueFormat::from_key(value).ok_or(FieldError::Choice)?
        }
        (Layer::Sensor { prefix, .. }, "prefix") => *prefix = value.into(),
        (Layer::Sensor { suffix, .. }, "suffix") => *suffix = value.into(),
        (Layer::Bar { min, max, .. }, "min")
        | (Layer::Ring { min, max, .. }, "min")
        | (Layer::Graph { min, max, .. }, "min") => {
            let v = num(value)?;
            if v >= *max {
                return Err(FieldError::Range);
            }
            *min = v;
        }
        (Layer::Bar { min, max, .. }, "max")
        | (Layer::Ring { min, max, .. }, "max")
        | (Layer::Graph { min, max, .. }, "max") => {
            let v = num(value)?;
            if v <= *min {
                return Err(FieldError::Range);
            }
            *max = v;
        }
        (Layer::Bar { vertical, .. }, "vertical") => *vertical = boolean(value),
        (Layer::Ring { thickness, .. }, "thickness") => *thickness = height_px(value)?.max(0.001),
        (Layer::Ring { start, .. }, "start") => *start = ranged(value, -360.0, 360.0)? as f32,
        (Layer::Ring { sweep, .. }, "sweep") => *sweep = ranged(value, -360.0, 360.0)? as f32,
        (Layer::Graph { points, .. }, "points") => {
            *points = ranged(value, 2.0, 3600.0)?.round() as u32
        }
        (Layer::Clock { format, .. }, "clock") => {
            *format = match value {
                "time" => ClockFormat::Time,
                "time_seconds" => ClockFormat::TimeSeconds,
                "date_long" => ClockFormat::DateLong,
                "date_short" => ClockFormat::DateShort,
                "weekday" => ClockFormat::Weekday,
                "date_iso" => ClockFormat::DateIso,
                "weekday_short" => ClockFormat::WeekdayShort,
                "weekday_short_en" => ClockFormat::WeekdayShortEn,
                "year" => ClockFormat::Year,
                "month" => ClockFormat::Month,
                "day" => ClockFormat::Day,
                "hour" => ClockFormat::Hour,
                "minute" => ClockFormat::Minute,
                "hour12" => ClockFormat::Hour12,
                "second" => ClockFormat::Second,
                _ => return Err(FieldError::Choice),
            }
        }
        _ => return Err(FieldError::Unknown),
    }
    Ok(())
}

/// Rückgängig und Wiederholen über Kopien des Themes (ohne Dateien, die ändern sich nur
/// durch Hinzufügen).
#[derive(Default)]
pub struct History {
    undo: Vec<Theme>,
    redo: Vec<Theme>,
    /// Letzte Änderung (Ebene, Feld). Mehrere Tastendrücke im selben Feld sind ein Schritt.
    last: Option<(Option<usize>, String)>,
}

const MAX_UNDO: usize = 200;

impl History {
    /// Vor einer Änderung aufrufen. `key` fasst aufeinanderfolgende Änderungen am selben
    /// Feld zusammen; `None` ist immer ein eigener Schritt.
    pub fn record(&mut self, before: &Theme, sel: Option<usize>, key: Option<&str>) {
        let this = key.map(|k| (sel, k.to_string()));
        if this.is_some() && this == self.last {
            return;
        }
        self.last = this;
        self.undo.push(before.clone());
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Nächste Änderung beginnt einen neuen Schritt (z. B. nach Auswahlwechsel).
    pub fn seal(&mut self) {
        self.last = None;
    }

    pub fn undo(&mut self, cur: &mut Theme) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(cur, prev));
        self.last = None;
        true
    }

    pub fn redo(&mut self, cur: &mut Theme) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(cur, next));
        self.last = None;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

// ---------------------------------------------------------------- Ebenen-Einstellungen (Fx)

/// Auswahlwert für „keine Verknüpfung“.
pub const NO_LINK: &str = "-";

/// Art einer eigenen Eigenschaft als Schlüssel.
pub fn prop_kind_key(k: &PropKind) -> &'static str {
    match k {
        PropKind::Color { .. } => "color",
        PropKind::Toggle { .. } => "toggle",
        PropKind::Slider { .. } => "slider",
        PropKind::Text { .. } => "text",
    }
}

/// Arten eigener Eigenschaften in der Reihenfolge, in der der Editor sie anbietet.
pub const PROP_KINDS: [&str; 4] = ["color", "toggle", "slider", "text"];

/// Höchstzahl eigener Eigenschaften je Theme.
pub const MAX_PROPS: usize = 32;

/// Felder für Name, Sichtbarkeit, Deckkraft, Drehung, Animation und Verknüpfungen einer Ebene.
/// Schlüssel beginnen mit `fx_`; Verknüpfungen erscheinen nur, wenn passende Eigenschaften
/// existieren.
pub fn fx_fields(e: &LayerEntry, props: &[UserProp], canvas: &Canvas) -> Vec<Field> {
    let fx = &e.fx;
    let ch = canvas.height;
    let mut f = vec![
        field("fx_name", FieldKind::Text, fx.name.clone()),
        field("fx_hidden", FieldKind::Bool, bool_s(fx.hidden)),
        field(
            "fx_opacity",
            FieldKind::Number,
            format!("{}", (fx.opacity * 100.0).round()),
        ),
        field("fx_rotate", FieldKind::Number, trim_num(fx.rotate)),
    ];
    let anims: Vec<&str> = Anim::ALL.iter().map(|a| a.key()).collect();
    f.push(choice("fx_anim", fx.anim.key(), &anims));
    if fx.anim != Anim::None {
        f.push(field("fx_period", FieldKind::Number, trim_num(fx.period)));
        if !matches!(
            fx.anim,
            Anim::Spin | Anim::ScrollLeft | Anim::ScrollRight | Anim::ScrollUp | Anim::ScrollDown
        ) {
            f.push(field(
                "fx_amount",
                FieldKind::Number,
                format!("{}", (fx.amount * 100.0).round()),
            ));
        }
    }
    let link = |key: &'static str, kind: &str, cur: &str| -> Option<Field> {
        let mut opts: Vec<String> = vec![NO_LINK.into()];
        opts.extend(
            props
                .iter()
                .filter(|p| prop_kind_key(&p.kind) == kind)
                .map(|p| p.id.clone()),
        );
        match kind {
            "toggle" => opts.extend(crate::model::SHOW_IF_BUILTIN.map(String::from)),
            "color" => opts.push(crate::model::COVER_COLOR.into()),
            _ => {}
        }
        if opts.len() == 1 {
            return None;
        }
        Some(Field {
            key,
            kind: FieldKind::Choice,
            value: if cur.is_empty() {
                NO_LINK.into()
            } else {
                cur.into()
            },
            options: opts,
        })
    };
    f.extend(link("fx_show_if", "toggle", &fx.show_if));
    if !matches!(e.layer, Layer::Image { .. } | Layer::Video { .. }) {
        f.extend(link("fx_color_from", "color", &fx.color_from));
    }
    if matches!(e.layer, Layer::Text { .. }) {
        f.extend(link("fx_text_from", "text", &fx.text_from));
    }
    f.extend(link("fx_opacity_from", "slider", &fx.opacity_from));
    // Feinheiten je nach Art der Ebene.
    match e.layer {
        Layer::Bar { .. } => {
            f.push(field(
                "fx_segments",
                FieldKind::Number,
                fx.segments.to_string(),
            ));
            f.push(field("fx_reverse", FieldKind::Bool, bool_s(fx.reverse)));
        }
        Layer::Ring { .. } => {
            f.push(field(
                "fx_segments",
                FieldKind::Number,
                fx.segments.to_string(),
            ));
            f.push(field("fx_square", FieldKind::Bool, bool_s(fx.square)));
        }
        Layer::Sensor { .. } => {
            f.push(field("fx_pad", FieldKind::Number, fx.pad.to_string()));
        }
        Layer::Graph { .. } => {
            f.push(field(
                "fx_line_width",
                FieldKind::Number,
                px(fx.line_width, ch),
            ));
            f.push(field("fx_fill", FieldKind::Color, fx.fill.clone()));
            f.push(field("fx_border", FieldKind::Color, fx.border.clone()));
            if !fx.border.is_empty() {
                f.push(field(
                    "fx_border_width",
                    FieldKind::Number,
                    px(fx.border_width, ch),
                ));
            }
        }
        _ => {}
    }
    // Zeiger: Bild dreht sich mit einem Sensorwert (z. B. Tachonadel).
    if matches!(e.layer, Layer::Image { .. }) {
        f.push(field(
            "fx_rotate_from",
            FieldKind::Choice,
            fx.rotate_from.clone(),
        ));
        if !fx.rotate_from.is_empty() {
            f.push(field(
                "fx_rotate_min",
                FieldKind::Number,
                fmt_num(fx.rotate_min),
            ));
            f.push(field(
                "fx_rotate_max",
                FieldKind::Number,
                fmt_num(fx.rotate_max),
            ));
            f.push(field(
                "fx_rotate_sweep",
                FieldKind::Number,
                trim_num(fx.rotate_sweep),
            ));
        }
    }
    f
}

fn trim_num(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn set_fx(
    fx: &mut Fx,
    is_text: bool,
    key: &str,
    value: &str,
    props: &[(String, &'static str)],
    canvas_height: f64,
) -> Result<(), FieldError> {
    let part = |v: &str| -> Result<f32, FieldError> {
        Ok((ranged(v, 0.0, 200.0)? / canvas_height) as f32)
    };
    let count =
        |v: &str, max: f64| -> Result<u32, FieldError> { Ok(ranged(v, 0.0, max)?.round() as u32) };
    let link = |kind: &str| -> Result<String, FieldError> {
        let v = value.trim();
        if v.is_empty() || v == NO_LINK {
            return Ok(String::new());
        }
        if props.iter().any(|(id, k)| id == v && *k == kind)
            || kind == "color" && v == crate::model::COVER_COLOR
            || kind == "toggle" && crate::model::SHOW_IF_BUILTIN.contains(&v)
        {
            Ok(v.to_string())
        } else {
            Err(FieldError::Choice)
        }
    };
    match key {
        "name" => fx.name = value.chars().take(64).collect(),
        "hidden" => fx.hidden = boolean(value),
        "opacity" => fx.opacity = (ranged(value, 0.0, 100.0)? / 100.0) as f32,
        "rotate" => fx.rotate = ranged(value, -360.0, 360.0)? as f32,
        "anim" => fx.anim = Anim::from_key(value).ok_or(FieldError::Choice)?,
        "period" => fx.period = ranged(value, 0.1, 600.0)? as f32,
        "amount" => fx.amount = (ranged(value, 0.0, 100.0)? / 100.0) as f32,
        "show_if" => fx.show_if = link("toggle")?,
        "color_from" => fx.color_from = link("color")?,
        "text_from" if is_text => fx.text_from = link("text")?,
        "opacity_from" => fx.opacity_from = link("slider")?,
        "segments" => fx.segments = count(value, 200.0)?,
        "reverse" => fx.reverse = boolean(value),
        "square" => fx.square = boolean(value),
        "pad" => fx.pad = count(value, 32.0)?,
        "fill" => fx.fill = opt_col(value)?,
        "border" => {
            fx.border = opt_col(value)?;
            // Ein neuer Rahmen soll sofort zu sehen sein.
            if !fx.border.is_empty() && fx.border_width == 0.0 {
                fx.border_width = part("2")?;
            }
        }
        "border_width" => fx.border_width = part(value)?,
        "line_width" => fx.line_width = part(value)?,
        "rotate_from" => {
            let v = match value.trim() {
                NO_LINK => "",
                v => v,
            };
            if !v.is_empty()
                && de_sensors::unit_of(v).is_none()
                && !crate::model::CLOCK_NEEDLES.contains(&v)
            {
                return Err(FieldError::Choice);
            }
            fx.rotate_from = v.to_string();
        }
        "rotate_min" => {
            let v = ranged(value, -1e12, 1e12)?;
            if v >= fx.rotate_max {
                return Err(FieldError::Range);
            }
            fx.rotate_min = v;
        }
        "rotate_max" => {
            let v = ranged(value, -1e12, 1e12)?;
            if v <= fx.rotate_min {
                return Err(FieldError::Range);
            }
            fx.rotate_max = v;
        }
        "rotate_sweep" => fx.rotate_sweep = ranged(value, -720.0, 720.0)? as f32,
        _ => return Err(FieldError::Unknown),
    }
    Ok(())
}

// ---------------------------------------------------------------- Eigene Eigenschaften

/// Legt eine eigene Eigenschaft an und liefert ihre Stelle. `label` ist der Anzeigename.
pub fn add_prop(theme: &mut Theme, kind: &str, label: &str) -> Option<usize> {
    if theme.properties.len() >= MAX_PROPS {
        return None;
    }
    let kind = match kind {
        "color" => PropKind::Color {
            value: "#5865f2".into(),
        },
        "toggle" => PropKind::Toggle { value: true },
        "slider" => PropKind::Slider {
            min: 0.0,
            max: 100.0,
            value: 100.0,
        },
        "text" => PropKind::Text {
            value: String::new(),
        },
        _ => return None,
    };
    let mut n = theme.properties.len() + 1;
    let id = loop {
        let id = format!("prop{n}");
        if !theme.properties.iter().any(|p| p.id == id) {
            break id;
        }
        n += 1;
    };
    theme.properties.push(UserProp {
        id,
        label: label.chars().take(48).collect(),
        kind,
    });
    Some(theme.properties.len() - 1)
}

/// Entfernt eine eigene Eigenschaft und löst alle Verknüpfungen darauf.
pub fn remove_prop(theme: &mut Theme, i: usize) {
    if i >= theme.properties.len() {
        return;
    }
    let id = theme.properties.remove(i).id;
    for l in &mut theme.layers {
        for s in [
            &mut l.fx.show_if,
            &mut l.fx.color_from,
            &mut l.fx.text_from,
            &mut l.fx.opacity_from,
        ] {
            if *s == id {
                s.clear();
            }
        }
    }
}

/// Ändert Name, Standardwert oder Grenzen einer eigenen Eigenschaft.
/// `key`: `label`, `value`, `min` oder `max`.
pub fn set_prop(theme: &mut Theme, i: usize, key: &str, value: &str) -> Result<(), FieldError> {
    let p = theme.properties.get_mut(i).ok_or(FieldError::Unknown)?;
    if key == "label" {
        p.label = value.chars().take(48).collect();
        return Ok(());
    }
    match (&mut p.kind, key) {
        (PropKind::Color { value: v }, "value") => *v = col(value)?,
        (PropKind::Toggle { value: v }, "value") => *v = boolean(value),
        (PropKind::Text { value: v }, "value") => *v = value.chars().take(200).collect(),
        (PropKind::Slider { min, max, value: v }, "value") => {
            *v = ranged(value, *min, *max)?;
        }
        (PropKind::Slider { min, max, value: v }, "min") => {
            *min = ranged(value, -1e6, *max - 0.001)?;
            *v = v.max(*min);
        }
        (PropKind::Slider { min, max, value: v }, "max") => {
            *max = ranged(value, *min + 0.001, 1e6)?;
            *v = v.min(*max);
        }
        _ => return Err(FieldError::Unknown),
    }
    Ok(())
}

/// Prüft einen Wert aus der Bibliothek gegen die Eigenschaft (für gespeicherte Werte).
pub fn valid_prop_value(p: &UserProp, value: &str) -> bool {
    match &p.kind {
        PropKind::Color { .. } => parse_color(value).is_some(),
        PropKind::Toggle { .. } => value == "true" || value == "false",
        PropKind::Text { .. } => value.chars().count() <= 200,
        PropKind::Slider { min, max, .. } => {
            value.parse::<f64>().is_ok_and(|v| v >= *min && v <= *max)
        }
    }
}

/// Fügt ein Video als Ebene ein (ganze Leinwand, gefüllt). `poster`: optionales Standbild
/// (PNG/JPEG-Bytes), das gezeigt wird, wo das Video nicht abgespielt werden kann.
pub fn add_video(
    pkg: &mut Package,
    name: &str,
    bytes: Vec<u8>,
    poster: Option<(&str, Vec<u8>)>,
) -> Result<usize, String> {
    if !crate::package::is_video_name(name) {
        return Err("kein unterstütztes Videoformat".into());
    }
    let src = import_asset(pkg, name, bytes)?;
    let poster = match poster {
        Some((n, b)) => Some(import_asset(pkg, n, b)?),
        None => None,
    };
    pkg.theme.layers.push(
        (Layer::Video {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            src,
            cover: true,
            poster,
            crop: None,
            rotate: 0,
        })
        .into(),
    );
    Ok(pkg.theme.layers.len() - 1)
}

#[cfg(test)]
mod detail_tests {
    use super::*;

    #[test]
    fn presets_stay_on_wide_and_tall_canvases() {
        for (w, h) in [(1920, 480), (462, 1920), (480, 480), (800, 480)] {
            let c = blank(w, h, "t").canvas;
            for layers in [
                split_clock(&c, false),
                split_clock(&c, true),
                date_block(&c),
            ] {
                for l in &layers {
                    let r = rect_of(l);
                    assert!(
                        r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1.001 && r.y + r.h <= 1.001,
                        "{w}×{h}: {r:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn gradient_can_be_set_and_removed() {
        let mut t = blank(480, 480, "t");
        t.layers.push(new_layer("text", &t.canvas).unwrap().into());
        set_field(&mut t, Some(0), "gradient", "#ff0000").unwrap();
        set_field(&mut t, Some(0), "gradient_dir", "grad_v").unwrap();
        let s = style_of(&t.layers[0]).unwrap();
        assert_eq!((s.gradient.as_str(), s.gradient_dir), ("#ff0000", 1));
        set_field(&mut t, Some(0), "gradient", "-").unwrap();
        assert!(style_of(&t.layers[0]).unwrap().gradient.is_empty());
    }

    #[test]
    fn bar_and_graph_details_are_editable() {
        let mut t = blank(800, 400, "t");
        t.layers.push(new_layer("bar", &t.canvas).unwrap().into());
        t.layers.push(new_layer("graph", &t.canvas).unwrap().into());
        set_field(&mut t, Some(0), "fx_segments", "12").unwrap();
        set_field(&mut t, Some(1), "fx_border", "#ffffff").unwrap();
        assert_eq!(t.layers[0].fx.segments, 12);
        assert!((t.layers[1].fx.border_width * 400.0 - 2.0).abs() < 0.01);
        let keys: Vec<_> = fx_fields(&t.layers[1], &[], &t.canvas)
            .iter()
            .map(|f| f.key)
            .collect();
        assert!(keys.contains(&"fx_fill") && keys.contains(&"fx_border_width"));
    }
}
