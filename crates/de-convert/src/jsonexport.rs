// SPDX-License-Identifier: GPL-3.0-or-later
//! Export as a libre-panel theme (folder with `theme.json`) and as a Bezel theme (`.bezeltheme`).
//!
//! Field names and meanings according to `docs/THEMES.md` from libre-panel and
//! `crates/bezel-themes/src/dto.rs` from Bezel (both GPL-3.0); no code was taken over.
//! Both formats know images, texts, clock, measurements, bars, rings, gradients and areas, so the
//! layers are kept individually (nothing is rendered into an image). The result has not been
//! verified with the programs themselves; this is also stated in the report.

use crate::{ConvertError, Report};
use de_theme::Package;
use de_theme::model::{Align, ClockFormat, Layer, LayerEntry, TextStyle, ValueFormat, parse_color};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// `#rrggbbaa` (lowercase), as Bezel writes it; libre-panel reads it as well.
fn color(c: &str) -> String {
    let [r, g, b, a] = parse_color(c).unwrap_or([255, 255, 255, 255]);
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// Pattern for clock and date (strftime-like in both). `bool`: exactly the same.
fn clock_pattern(f: ClockFormat) -> (&'static str, bool) {
    match f {
        ClockFormat::Time => ("%H:%M", true),
        ClockFormat::TimeSeconds => ("%H:%M:%S", true),
        ClockFormat::DateLong => ("%A, %d. %B", false),
        ClockFormat::DateShort => ("%d.%m.%Y", false),
        ClockFormat::Weekday => ("%A", true),
        ClockFormat::DateIso => ("%Y-%m-%d", true),
        ClockFormat::WeekdayShort | ClockFormat::WeekdayShortEn => ("%a", true),
        ClockFormat::Year => ("%Y", true),
        ClockFormat::Month => ("%m", true),
        ClockFormat::Day => ("%d", true),
        ClockFormat::Hour => ("%H", true),
        ClockFormat::Minute => ("%M", true),
        ClockFormat::Hour12 => ("%I", true),
        ClockFormat::Second => ("%S", true),
    }
}

/// Sizes in pixels of the canvas.
struct Px {
    w: f32,
    h: f32,
}

impl Px {
    fn r(&self, r: &de_theme::model::Rect) -> (f32, f32, f32, f32) {
        (
            (r.x * self.w).round(),
            (r.y * self.h).round(),
            (r.w * self.w).round().max(1.0),
            (r.h * self.h).round().max(1.0),
        )
    }
}

/// Common properties of a layer: name, whether it counts, and what is lost among the effects.
fn entry_info(i: usize, e: &LayerEntry, why: &mut Vec<(&'static str, &'static str)>) -> String {
    let fx = &e.fx;
    if fx.anim != Default::default() {
        why.push(("Animation nicht übernommen", "animation not kept"));
    }
    if !fx.show_if.is_empty() {
        why.push((
            "immer sichtbar (Bedingung aus den Eigenschaften entfällt)",
            "always shown (property condition dropped)",
        ));
    }
    if fx.name.is_empty() {
        format!("#{} {}", i + 1, de_theme::edit::kind_of(&e.layer))
    } else {
        format!("#{} {}", i + 1, fx.name)
    }
}

fn finish(report: &mut Report, label: String, why: Vec<(&'static str, &'static str)>) {
    if why.is_empty() {
        report.taken(label);
    } else {
        let de: Vec<&str> = why.iter().map(|w| w.0).collect();
        let en: Vec<&str> = why.iter().map(|w| w.1).collect();
        report.approx(label, &de.join("; "), &en.join("; "));
    }
}

fn is_font_asset(font: &str) -> bool {
    let f = font.to_ascii_lowercase();
    f.starts_with("assets/") && (f.ends_with(".ttf") || f.ends_with(".otf"))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ConvertError> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| ConvertError::Io(e.to_string()))?;
    }
    std::fs::write(path, bytes).map_err(|e| ConvertError::Io(e.to_string()))
}

// ---------------------------------------------------------------------- libre-panel

/// Display Engine sensor → libre-panel. `bool`: exactly the same.
fn lp_sensor(s: &str) -> Option<(String, bool)> {
    let exact = |k: &str| Some((k.to_string(), true));
    match s {
        "cpu.load" | "cpu.temp" | "cpu.power" | "gpu.load" | "gpu.temp" | "gpu.power"
        | "mem.load" | "mem.used" | "mem.total" | "net.down" | "net.up" | "game.fps" => exact(s),
        "cpu.clock" => exact("cpu.freq"),
        "gpu.clock" => exact("gpu.freq"),
        "gpu.fan.rpm" => exact("gpu.fan"),
        "gpu.fan" => exact("gpu.fan.percent"),
        "gpu.vram.used" => exact("gpu.mem.used"),
        "gpu.vram.total" => exact("gpu.mem.total"),
        "uptime" => exact("sys.uptime"),
        // libre-panel only knows "the" drive (system drive).
        "disk.C.load" | "disk.C.used" | "disk.C.total" => {
            Some((format!("disk.{}", &s[7..]), false))
        }
        k => {
            let p: Vec<&str> = k.split('.').collect();
            match p.as_slice() {
                ["cpu", "core", n, "load"] if n.parse::<u32>().is_ok() => exact(k),
                _ => None,
            }
        }
    }
}

/// Format of a measurement value for libre-panel. `bool`: exactly the same.
fn lp_format(sensor: &str, f: ValueFormat) -> (String, bool) {
    let bytes = matches!(
        sensor,
        "mem.used"
            | "mem.total"
            | "gpu.vram.used"
            | "gpu.vram.total"
            | "disk.C.used"
            | "disk.C.total"
    );
    let rate = matches!(sensor, "net.up" | "net.down");
    match f {
        ValueFormat::ValueUnit if rate => ("{value:bytes}/s".into(), true),
        ValueFormat::ValueUnit if bytes => ("{value:bytes}".into(), true),
        ValueFormat::ValueUnit if sensor == "uptime" => ("{value:duration}".into(), true),
        ValueFormat::ValueUnit => ("{value:.0f}{unit}".into(), true),
        ValueFormat::Value => ("{value:.0f}".into(), true),
        ValueFormat::Gb => ("{value:gb}".into(), true),
        ValueFormat::Mb => ("{value:mb}".into(), true),
        _ => ("{value:.0f}".into(), false),
    }
}

struct LpOut {
    px: Px,
    assets: BTreeMap<String, Vec<u8>>,
}

impl LpOut {
    /// Font and text fields: `x` depends on `align`, `y` is the top edge of the line.
    fn text_fields(
        &mut self,
        pkg: &Package,
        rect: &de_theme::model::Rect,
        st: &TextStyle,
        why: &mut Vec<(&'static str, &'static str)>,
    ) -> serde_json::Map<String, Value> {
        let (x, y, w, h) = self.px.r(rect);
        let size = (st.size * self.px.h).round().max(1.0);
        // Display Engine places the line vertically centered in the rectangle (line height 1.25
        // em).
        let top = (y + (h - size * 1.25) / 2.0).round();
        let (ax, align) = match st.align {
            Align::Left => (x, "left"),
            Align::Center => ((x + w / 2.0).round(), "center"),
            Align::Right => (x + w, "right"),
        };
        let mut m = serde_json::Map::new();
        m.insert("x".into(), json!(ax));
        m.insert("y".into(), json!(top));
        m.insert("align".into(), json!(align));
        m.insert("font_size".into(), json!(size));
        m.insert("color".into(), json!(color(&st.color)));
        if is_font_asset(&st.font)
            && let Some(bytes) = pkg.assets.get(&st.font)
        {
            self.assets.insert(st.font.clone(), bytes.clone());
            m.insert("font".into(), json!(st.font));
        } else {
            why.push((
                "Schrift durch Barlow (in libre-panel eingebaut) ersetzt",
                "font replaced by Barlow (built into libre-panel)",
            ));
            let f = if st.bold {
                "builtin:Barlow-Bold"
            } else {
                "builtin:Barlow-Regular"
            };
            m.insert("font".into(), json!(f));
        }
        if w > 0.0 {
            m.insert("max_width".into(), json!(w));
        }
        m
    }
}

/// Write the theme as a libre-panel theme into the folder `dir` (`theme.json` + `assets/`).
pub fn export_libre_panel(pkg: &Package, dir: &Path) -> Result<Report, ConvertError> {
    let t = &pkg.theme;
    let mut report = Report::default();
    report.note(
        "Nicht mit libre-panel geprüft: bitte dort ausprobieren.",
        "Not tested with libre-panel: please try it there.",
    );
    let mut out = LpOut {
        px: Px {
            w: t.canvas.width as f32,
            h: t.canvas.height as f32,
        },
        assets: BTreeMap::new(),
    };
    let mut widgets = Vec::new();
    for (i, e) in t.layers.iter().enumerate() {
        let mut why = Vec::new();
        let label = entry_info(i, e, &mut why);
        if e.fx.hidden {
            report.lost(label, "ausgeblendet", "hidden");
            continue;
        }
        let mut w = serde_json::Map::new();
        w.insert("id".into(), json!(format!("layer{}", i + 1)));
        let rect_of = |r: &de_theme::model::Rect, w: &mut serde_json::Map<String, Value>| {
            let (x, y, ww, hh) = out.px.r(r);
            w.insert("x".into(), json!(x));
            w.insert("y".into(), json!(y));
            w.insert("w".into(), json!(ww));
            w.insert("h".into(), json!(hh));
        };
        if e.layer.is_media() {
            report.lost(
                label,
                "Musik-Anzeige gibt es in diesem Format nicht",
                "this format has no music display",
            );
            continue;
        }
        if matches!(e.layer, Layer::Particles { .. }) {
            report.lost(
                label,
                "Effekte gibt es in diesem Format nicht",
                "this format has no effects",
            );
            continue;
        }
        if matches!(e.layer, Layer::Model { .. }) {
            report.lost(
                label,
                "3D-Objekte gibt es in diesem Format nicht",
                "this format has no 3D objects",
            );
            continue;
        }
        let kind = match &e.layer {
            Layer::Model { .. } | Layer::Particles { .. } => unreachable!("oben ausgeschlossen"),
            Layer::Cover { .. } | Layer::Visualizer { .. } => unreachable!("oben ausgeschlossen"),
            Layer::Rect {
                rect,
                color: c,
                radius,
            } => {
                rect_of(rect, &mut w);
                w.insert("color".into(), json!(color(c)));
                if *radius > 0.0 {
                    w.insert("radius".into(), json!((radius * out.px.h).round()));
                }
                "rect"
            }
            Layer::Image { rect, src, cover }
            | Layer::Video {
                rect, src, cover, ..
            } => {
                let src = match &e.layer {
                    Layer::Video { poster, .. } => {
                        why.push(("Video als Standbild", "video as a still image"));
                        match poster {
                            Some(p) => p.clone(),
                            None => {
                                report.lost(
                                    label,
                                    "Video ohne Standbild",
                                    "video without a still image",
                                );
                                continue;
                            }
                        }
                    }
                    _ => src.clone(),
                };
                let Some(bytes) = pkg.assets.get(&src) else {
                    report.lost(
                        label,
                        "Bilddatei fehlt im Theme",
                        "image file missing in the theme",
                    );
                    continue;
                };
                out.assets.insert(src.clone(), bytes.clone());
                rect_of(rect, &mut w);
                w.insert("src".into(), json!(src));
                w.insert(
                    "fit".into(),
                    json!(if *cover { "cover" } else { "contain" }),
                );
                "image"
            }
            Layer::Text { rect, text, style } => {
                w.extend(out.text_fields(pkg, rect, style, &mut why));
                w.insert("text".into(), json!(text));
                "text"
            }
            Layer::Clock {
                rect,
                format,
                style,
            } => {
                let (p, exact) = clock_pattern(*format);
                if !exact {
                    why.push(("Datumsformat angenähert", "date format approximated"));
                }
                w.extend(out.text_fields(pkg, rect, style, &mut why));
                w.insert("format".into(), json!(p));
                "clock"
            }
            Layer::Sensor {
                rect,
                sensor,
                format,
                prefix,
                suffix,
                style,
            } => {
                let Some((key, exact)) = lp_sensor(sensor) else {
                    report.lost(
                        label,
                        &format!("Messwert „{sensor}“ gibt es in libre-panel nicht"),
                        &format!("there is no \"{sensor}\" reading in libre-panel"),
                    );
                    continue;
                };
                if !exact {
                    why.push((
                        "Systemlaufwerk statt Laufwerk C:",
                        "system drive instead of drive C:",
                    ));
                }
                let (f, same) = lp_format(sensor, *format);
                if !same {
                    why.push(("Zahlenformat angenähert", "number format approximated"));
                }
                w.extend(out.text_fields(pkg, rect, style, &mut why));
                w.insert("sensor".into(), json!(key));
                // Brackets in fixed text would be read as placeholders.
                let esc = |s: &str| s.replace('{', "(").replace('}', ")");
                w.insert(
                    "format".into(),
                    json!(format!("{}{f}{}", esc(prefix), esc(suffix))),
                );
                "metric"
            }
            Layer::Bar {
                rect,
                sensor,
                min,
                max,
                color: c,
                background,
                radius,
                vertical,
            } => {
                let Some((key, exact)) = lp_sensor(sensor) else {
                    report.lost(
                        label,
                        &format!("Messwert „{sensor}“ gibt es in libre-panel nicht"),
                        &format!("there is no \"{sensor}\" reading in libre-panel"),
                    );
                    continue;
                };
                if !exact {
                    why.push((
                        "Systemlaufwerk statt Laufwerk C:",
                        "system drive instead of drive C:",
                    ));
                }
                rect_of(rect, &mut w);
                w.insert("sensor".into(), json!(key));
                w.insert("min".into(), json!(min));
                w.insert("max".into(), json!(max));
                w.insert("color".into(), json!(color(c)));
                w.insert("background".into(), json!(color(background)));
                if *radius > 0.0 {
                    w.insert("radius".into(), json!((radius * out.px.h).round()));
                }
                if *vertical {
                    w.insert("direction".into(), json!("up"));
                }
                "bar"
            }
            Layer::Ring {
                rect,
                sensor,
                min,
                max,
                color: c,
                background,
                thickness,
                start,
                sweep,
            } => {
                let Some((key, exact)) = lp_sensor(sensor) else {
                    report.lost(
                        label,
                        &format!("Messwert „{sensor}“ gibt es in libre-panel nicht"),
                        &format!("there is no \"{sensor}\" reading in libre-panel"),
                    );
                    continue;
                };
                if !exact {
                    why.push((
                        "Systemlaufwerk statt Laufwerk C:",
                        "system drive instead of drive C:",
                    ));
                }
                rect_of(rect, &mut w);
                // libre-panel: degrees clockwise from 3 o'clock; Display Engine: from 12 o'clock.
                let s = start - 90.0;
                w.insert("sensor".into(), json!(key));
                w.insert("min".into(), json!(min));
                w.insert("max".into(), json!(max));
                w.insert("start_angle".into(), json!(s));
                w.insert("end_angle".into(), json!(s + sweep));
                w.insert(
                    "thickness".into(),
                    json!((thickness * out.px.h).round().max(1.0)),
                );
                w.insert("color".into(), json!(color(c)));
                w.insert("background".into(), json!(color(background)));
                "gauge"
            }
            Layer::Graph {
                rect,
                sensor,
                min,
                max,
                color: c,
                points,
            } => {
                let Some((key, exact)) = lp_sensor(sensor) else {
                    report.lost(
                        label,
                        &format!("Messwert „{sensor}“ gibt es in libre-panel nicht"),
                        &format!("there is no \"{sensor}\" reading in libre-panel"),
                    );
                    continue;
                };
                if !exact {
                    why.push((
                        "Systemlaufwerk statt Laufwerk C:",
                        "system drive instead of drive C:",
                    ));
                }
                rect_of(rect, &mut w);
                w.insert("sensor".into(), json!(key));
                w.insert("min".into(), json!(min));
                w.insert("max".into(), json!(max));
                w.insert("history".into(), json!(points));
                w.insert("color".into(), json!(color(c)));
                "graph"
            }
        };
        w.insert("type".into(), json!(kind));
        if e.fx.opacity < 0.999 {
            w.insert("opacity".into(), json!(e.fx.opacity.clamp(0.0, 1.0)));
        }
        if e.fx.rotate != 0.0 {
            w.insert("rotate".into(), json!(e.fx.rotate));
        }
        widgets.push(Value::Object(w));
        finish(&mut report, label, why);
    }
    lost_extras(pkg, &mut report);
    let (cw, ch) = (t.canvas.width, t.canvas.height);
    let mut theme = json!({
        "format": "libre-panel-theme/1",
        "name": t.meta.name,
        "display": {
            "model": "custom",
            "orientation": if cw >= ch { "landscape" } else { "portrait" },
            "width": cw,
            "height": ch,
        },
        "background": { "color": color(&t.canvas.background) },
        "refresh_ms": t.canvas.refresh_ms,
        "widgets": widgets,
    });
    if !t.meta.author.is_empty() {
        theme["author"] = json!(t.meta.author);
    }
    if !t.meta.license.is_empty() {
        theme["license"] = json!(t.meta.license);
    }
    std::fs::create_dir_all(dir).map_err(|e| ConvertError::Io(e.to_string()))?;
    let mut text =
        serde_json::to_vec_pretty(&theme).map_err(|e| ConvertError::Json(e.to_string()))?;
    text.push(b'\n');
    write_file(&dir.join("theme.json"), &text)?;
    for (name, bytes) in &out.assets {
        write_file(&dir.join(name), bytes)?;
    }
    Ok(report)
}

/// What both formats do not know.
fn lost_extras(pkg: &Package, report: &mut Report) {
    if !pkg.theme.properties.is_empty() {
        report.note(
            "Eigene Eigenschaften gelten mit ihrem eingestellten Wert; einstellen kann man sie dort nicht.",
            "Custom properties keep their current value; they cannot be changed there.",
        );
    }
    if pkg.theme.audio.is_some() {
        report.lost(
            "Ton",
            "Ton gibt es im Zielformat nicht",
            "the target format has no sound",
        );
    }
}

// ---------------------------------------------------------------------- Bezel

/// Display Engine sensor → Bezel. `bool`: exactly the same.
fn bz_sensor(s: &str) -> Option<(&'static str, bool)> {
    Some(match s {
        "cpu.load" => ("cpu.usage", true),
        "cpu.clock" => ("cpu.frequency", true),
        "cpu.temp" => ("cpu.temperature", true),
        "cpu.power" => ("cpu.power", true),
        "gpu.load" => ("gpu.usage", true),
        "gpu.temp" => ("gpu.temperature", true),
        "gpu.power" => ("gpu.power", true),
        "gpu.clock" => ("gpu.frequency", true),
        "gpu.vram.used" => ("gpu.memory.used", true),
        "gpu.vram.total" => ("gpu.memory.total", true),
        "mem.load" => ("memory.percent", true),
        "mem.used" => ("memory.used", true),
        "mem.total" => ("memory.total", true),
        "net.down" => ("net.down", true),
        "net.up" => ("net.up", true),
        "uptime" => ("system.uptime", true),
        // Bezel knows the main drive as "root".
        "disk.C.used" => ("disk.root.used", false),
        "disk.C.total" => ("disk.root.total", false),
        "disk.C.free" => ("disk.root.free", false),
        "disk.C.load" => ("disk.root.percent", false),
        _ => return None,
    })
}

fn bz_binding(key: &str, min: f64, max: f64) -> Value {
    json!({ "key": key, "min": min, "max": max })
}

fn bz_style(
    pkg: &Package,
    st: &TextStyle,
    h: f32,
    assets: &mut BTreeMap<String, Vec<u8>>,
) -> Value {
    let mut font = json!({
        "family": st.font,
        "weight": if st.bold { 700 } else { 400 },
        "italic": false,
    });
    if is_font_asset(&st.font)
        && let Some(bytes) = pkg.assets.get(&st.font)
    {
        assets.insert(st.font.clone(), bytes.clone());
        let fam = Path::new(&st.font)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        font["family"] = json!(fam);
        font["asset"] = json!(st.font);
    }
    json!({
        "font": font,
        "size": (st.size * h).round().max(1.0),
        "paint": color(&st.color),
        "align": match st.align { Align::Left => "left", Align::Center => "center", Align::Right => "right" },
        "valign": "middle",
        "letterSpacing": 0.0,
    })
}

/// Write the theme as a Bezel theme: `.bezeltheme` (zip) or, with a different extension, a folder
/// with `theme.json` and `assets/`.
pub fn export_bezel(pkg: &Package, out_path: &Path) -> Result<Report, ConvertError> {
    let t = &pkg.theme;
    let mut report = Report::default();
    report.note(
        "Nicht mit Bezel geprüft: bitte dort ausprobieren.",
        "Not tested with Bezel: please try it there.",
    );
    let px = Px {
        w: t.canvas.width as f32,
        h: t.canvas.height as f32,
    };
    let mut assets = BTreeMap::new();
    let mut elements = Vec::new();
    for (i, e) in t.layers.iter().enumerate() {
        let mut why = Vec::new();
        let label = entry_info(i, e, &mut why);
        if e.fx.hidden {
            report.lost(label, "ausgeblendet", "hidden");
            continue;
        }
        if e.fx.rotate != 0.0 {
            why.push(("Drehung nicht übernommen", "rotation not kept"));
        }
        let rect = de_theme::edit::rect_of(&e.layer);
        let missing = |report: &mut Report, label: String, sensor: &str| {
            report.lost(
                label,
                &format!("Messwert „{sensor}“ gibt es in Bezel nicht"),
                &format!("there is no \"{sensor}\" reading in Bezel"),
            );
        };
        if e.layer.is_media() {
            report.lost(
                label,
                "Musik-Anzeige gibt es in diesem Format nicht",
                "this format has no music display",
            );
            continue;
        }
        if matches!(e.layer, Layer::Particles { .. }) {
            report.lost(
                label,
                "Effekte gibt es in diesem Format nicht",
                "this format has no effects",
            );
            continue;
        }
        if matches!(e.layer, Layer::Model { .. }) {
            report.lost(
                label,
                "3D-Objekte gibt es in diesem Format nicht",
                "this format has no 3D objects",
            );
            continue;
        }
        let kind = match &e.layer {
            Layer::Model { .. } | Layer::Particles { .. } => unreachable!("oben ausgeschlossen"),
            Layer::Cover { .. } | Layer::Visualizer { .. } => unreachable!("oben ausgeschlossen"),
            Layer::Rect {
                color: c, radius, ..
            } => json!({
                "type": "shape",
                "shape": "rect",
                "radius": (radius * px.h).round(),
                "fill": color(c),
            }),
            Layer::Image { src, cover, .. } | Layer::Video { src, cover, .. } => {
                let src = match &e.layer {
                    Layer::Video { poster, .. } => {
                        why.push(("Video als Standbild", "video as a still image"));
                        match poster {
                            Some(p) => p.clone(),
                            None => {
                                report.lost(
                                    label,
                                    "Video ohne Standbild",
                                    "video without a still image",
                                );
                                continue;
                            }
                        }
                    }
                    _ => src.clone(),
                };
                let Some(bytes) = pkg.assets.get(&src) else {
                    report.lost(
                        label,
                        "Bilddatei fehlt im Theme",
                        "image file missing in the theme",
                    );
                    continue;
                };
                assets.insert(src.clone(), bytes.clone());
                json!({ "type": "image", "asset": src, "fit": if *cover { "cover" } else { "contain" } })
            }
            Layer::Text { text, style, .. } => json!({
                "type": "text",
                "content": { "type": "static", "text": text },
                "style": bz_style(pkg, style, px.h, &mut assets),
            }),
            Layer::Clock { format, style, .. } => {
                let (p, exact) = clock_pattern(*format);
                if !exact {
                    why.push(("Datumsformat angenähert", "date format approximated"));
                }
                json!({
                    "type": "text",
                    "content": { "type": "clock", "pattern": p },
                    "style": bz_style(pkg, style, px.h, &mut assets),
                })
            }
            Layer::Sensor {
                sensor,
                format,
                prefix,
                suffix,
                style,
                ..
            } => {
                let Some((key, exact)) = bz_sensor(sensor) else {
                    missing(&mut report, label, sensor);
                    continue;
                };
                if !exact {
                    why.push((
                        "Hauptlaufwerk statt Laufwerk C:",
                        "main drive instead of drive C:",
                    ));
                }
                let show_unit = matches!(format, ValueFormat::ValueUnit);
                if !matches!(format, ValueFormat::ValueUnit | ValueFormat::Value) {
                    why.push(("Zahlenformat angenähert", "number format approximated"));
                }
                let mut f =
                    json!({ "showUnit": show_unit, "fahrenheit": false, "decimalBytes": false });
                if matches!(format, ValueFormat::Value) {
                    f["decimals"] = json!(0);
                }
                json!({
                    "type": "text",
                    "content": { "type": "sensor", "key": key, "format": f, "prefix": prefix, "suffix": suffix },
                    "style": bz_style(pkg, style, px.h, &mut assets),
                })
            }
            Layer::Bar {
                sensor,
                min,
                max,
                color: c,
                background,
                radius,
                vertical,
                ..
            } => {
                let Some((key, exact)) = bz_sensor(sensor) else {
                    missing(&mut report, label, sensor);
                    continue;
                };
                if !exact {
                    why.push((
                        "Hauptlaufwerk statt Laufwerk C:",
                        "main drive instead of drive C:",
                    ));
                }
                json!({
                    "type": "bar",
                    "binding": bz_binding(key, *min, *max),
                    "direction": if *vertical { "bottomToTop" } else { "leftToRight" },
                    "fill": color(c),
                    "track": color(background),
                    "radius": (radius * px.h).round(),
                })
            }
            Layer::Ring {
                sensor,
                min,
                max,
                color: c,
                background,
                thickness,
                start,
                sweep,
                ..
            } => {
                let Some((key, exact)) = bz_sensor(sensor) else {
                    missing(&mut report, label, sensor);
                    continue;
                };
                if !exact {
                    why.push((
                        "Hauptlaufwerk statt Laufwerk C:",
                        "main drive instead of drive C:",
                    ));
                }
                // Bezel counts clockwise from 12 o'clock like Display Engine.
                json!({
                    "type": "ring",
                    "binding": bz_binding(key, *min, *max),
                    "startAngle": start,
                    "sweep": sweep,
                    "thickness": (thickness * px.h).round().max(1.0),
                    "clockwise": true,
                    "fill": color(c),
                    "track": color(background),
                    "roundCaps": false,
                })
            }
            Layer::Graph {
                sensor,
                min,
                max,
                color: c,
                points,
                ..
            } => {
                let Some((key, exact)) = bz_sensor(sensor) else {
                    missing(&mut report, label, sensor);
                    continue;
                };
                if !exact {
                    why.push((
                        "Hauptlaufwerk statt Laufwerk C:",
                        "main drive instead of drive C:",
                    ));
                }
                json!({
                    "type": "graph",
                    "binding": bz_binding(key, *min, *max),
                    "history": (*points).clamp(2, u16::MAX as u32),
                    "style": "line",
                    "color": color(c),
                    "lineWidth": 2.0,
                    "autoscale": false,
                })
            }
        };
        let (x, y, w, h) = px.r(&rect);
        elements.push(json!({
            "id": elements.len() as u32 + 1,
            "name": if e.fx.name.is_empty() { de_theme::edit::kind_of(&e.layer).to_string() } else { e.fx.name.clone() },
            "frame": { "x": x, "y": y, "width": w, "height": h },
            "opacity": e.fx.opacity.clamp(0.0, 1.0),
            "visible": true,
            "locked": false,
            "kind": kind,
        }));
        finish(&mut report, label, why);
    }
    lost_extras(pkg, &mut report);
    let (cw, ch) = (t.canvas.width, t.canvas.height);
    let theme = json!({
        "schema": 1,
        "name": t.meta.name,
        "canvas": { "width": cw, "height": ch },
        "orientation": if cw >= ch { "landscape" } else { "portrait" },
        "refreshSeconds": (t.canvas.refresh_ms as f32 / 1000.0).max(0.25),
        "background": { "type": "color", "color": color(&t.canvas.background) },
        "elements": elements,
    });
    let mut text =
        serde_json::to_vec_pretty(&theme).map_err(|e| ConvertError::Json(e.to_string()))?;
    text.push(b'\n');
    let zipped = out_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bezeltheme"));
    if !zipped {
        std::fs::create_dir_all(out_path).map_err(|e| ConvertError::Io(e.to_string()))?;
        write_file(&out_path.join("theme.json"), &text)?;
        for (name, bytes) in &assets {
            write_file(&out_path.join(name), bytes)?;
        }
        return Ok(report);
    }
    let io = |e: std::io::Error| ConvertError::Io(e.to_string());
    let zip_err = |e: zip::result::ZipError| ConvertError::Io(e.to_string());
    if let Some(p) = out_path.parent() {
        std::fs::create_dir_all(p).map_err(io)?;
    }
    let tmp = out_path.with_extension("bezeltheme.tmp");
    {
        let f = std::fs::File::create(&tmp).map_err(io)?;
        let mut z = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        z.start_file("theme.json", opts).map_err(zip_err)?;
        z.write_all(&text).map_err(io)?;
        for (name, bytes) in &assets {
            z.start_file(name.as_str(), opts).map_err(zip_err)?;
            z.write_all(bytes).map_err(io)?;
        }
        z.finish().map_err(zip_err)?;
    }
    std::fs::rename(&tmp, out_path).map_err(io)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_rrggbbaa() {
        assert_eq!(color("#FF8800"), "#ff8800ff");
        assert_eq!(color("#11223344"), "#11223344");
    }

    #[test]
    fn sensor_tables_match_the_importers() {
        // What goes beyond this must be read again in exactly the same way by the own import.
        for s in [
            "cpu.load",
            "cpu.clock",
            "gpu.vram.used",
            "uptime",
            "gpu.fan",
            "cpu.core.3.load",
        ] {
            let (k, _) = lp_sensor(s).unwrap();
            assert_eq!(
                crate::jsonthemes::lp_sensor_pub(&k).as_deref(),
                Some(s),
                "{s}"
            );
        }
        for s in [
            "cpu.load",
            "cpu.clock",
            "gpu.load",
            "mem.used",
            "uptime",
            "cpu.temp",
        ] {
            let (k, _) = bz_sensor(s).unwrap();
            assert_eq!(
                crate::jsonthemes::bz_sensor_pub(k).as_deref(),
                Some(s),
                "{s}"
            );
        }
        assert!(lp_sensor("weather.temp").is_none());
        assert!(bz_sensor("game.fps").is_none());
    }
}
