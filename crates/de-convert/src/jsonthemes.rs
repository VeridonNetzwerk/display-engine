// SPDX-License-Identifier: GPL-3.0-or-later
//! Import von `theme.json` aus libre-panel und Bezel (Ordner oder `.bezeltheme`-Zip).
//!
//! Beide Formate sind JSON. Gelesen wird nur, was hier steht: bekannte Felder werden
//! umgerechnet, alles andere landet als „verloren“ im Bericht. Dateien (Bilder, Schriften)
//! kommen nur aus dem Theme-Ordner bzw. aus dem Zip, nie von außerhalb.
//!
//! Feldbedeutungen laut `docs/THEMES.md` von libre-panel und `crates/bezel-core/src/domain/
//! theme.rs` von Bezel (beide GPL-3.0); Code wurde nicht übernommen.

use crate::common::{Builder, range_of, value_format};
use crate::{ConvertError, Format, Imported};
use de_theme::model::{Align, ClockFormat, Layer, Rect};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Größte `theme.json`.
const MAX_JSON: u64 = 4 * 1024 * 1024;
/// Größte Einzeldatei (Bild, Schrift) aus dem Theme.
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// Höchstens so viel wird aus einem Zip insgesamt entpackt.
const MAX_ZIP_TOTAL: u64 = 96 * 1024 * 1024;
const MAX_ZIP_FILES: usize = 512;

/// Woher Dateien des Themes kommen.
enum Source {
    Dir(PathBuf),
    Zip(HashMap<String, Vec<u8>>),
}

fn clean_rel(rel: &str) -> Option<String> {
    let r = rel.trim().replace('\\', "/");
    if r.is_empty() || r.starts_with('/') || r.contains(':') || r.split('/').any(|p| p == "..") {
        return None;
    }
    Some(r.trim_start_matches("./").to_string())
}

impl Source {
    fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let rel = clean_rel(rel)?;
        match self {
            Source::Dir(d) => {
                let p = crate::turing::inside(d, &rel)?;
                let m = std::fs::metadata(&p).ok()?;
                (m.is_file() && m.len() <= MAX_FILE)
                    .then(|| std::fs::read(&p).ok())
                    .flatten()
            }
            Source::Zip(files) => files.get(&rel).cloned(),
        }
    }
}

/// Entpackt ein Zip in den Speicher, mit Grenzen gegen übergroße Archive.
fn read_zip(path: &Path) -> Result<HashMap<String, Vec<u8>>, ConvertError> {
    let f = std::fs::File::open(path).map_err(|e| ConvertError::Io(e.to_string()))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| ConvertError::Io(e.to_string()))?;
    if z.len() > MAX_ZIP_FILES {
        return Err(ConvertError::TooLarge);
    }
    let mut out = HashMap::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| ConvertError::Io(e.to_string()))?;
        if e.is_dir() {
            continue;
        }
        let Some(name) = clean_rel(e.name()) else {
            continue;
        };
        let mut buf = Vec::new();
        // Nie mehr lesen als erlaubt, egal was im Zip-Kopf steht.
        (&mut e)
            .take(MAX_FILE + 1)
            .read_to_end(&mut buf)
            .map_err(|e| ConvertError::Io(e.to_string()))?;
        total += buf.len() as u64;
        if buf.len() as u64 > MAX_FILE || total > MAX_ZIP_TOTAL {
            return Err(ConvertError::TooLarge);
        }
        out.insert(name, buf);
    }
    Ok(out)
}

/// Welches JSON-Format? `None`: keines von beiden.
pub fn sniff(v: &Value) -> Option<Format> {
    if v["format"]
        .as_str()
        .is_some_and(|f| f.starts_with("libre-panel-theme/"))
    {
        Some(Format::LibrePanel)
    } else if v["schema"].is_number() && v["elements"].is_array() && v["canvas"].is_object() {
        Some(Format::Bezel)
    } else {
        None
    }
}

fn parse_json(bytes: &[u8]) -> Result<Value, ConvertError> {
    if bytes.len() as u64 > MAX_JSON {
        return Err(ConvertError::TooLarge);
    }
    serde_json::from_slice(bytes).map_err(|e| ConvertError::Json(e.to_string()))
}

/// `theme.json` (Datei oder Ordner) oder `.bezeltheme`.
pub fn import(path: &Path) -> Result<Imported, ConvertError> {
    // Zip an Endung oder Inhalt erkennen (auch umbenannte `.bezeltheme`).
    let is_zip = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bezeltheme"))
        || (path.is_file()
            && std::fs::File::open(path).is_ok_and(|mut f| {
                let mut m = [0u8; 4];
                f.read_exact(&mut m).is_ok() && m == [b'P', b'K', 3, 4]
            }));
    let (json, src, name) = if is_zip {
        let meta = std::fs::metadata(path).map_err(|e| ConvertError::Io(e.to_string()))?;
        if meta.len() > MAX_ZIP_TOTAL {
            return Err(ConvertError::TooLarge);
        }
        let files = read_zip(path)?;
        let j = files.get("theme.json").ok_or(ConvertError::NotTheme)?;
        let v = parse_json(j)?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        (v, Source::Zip(files), stem)
    } else {
        let file = if path.is_dir() {
            path.join("theme.json")
        } else {
            path.to_path_buf()
        };
        let meta = std::fs::metadata(&file).map_err(|e| ConvertError::Io(e.to_string()))?;
        if meta.len() > MAX_JSON {
            return Err(ConvertError::TooLarge);
        }
        let bytes = std::fs::read(&file).map_err(|e| ConvertError::Io(e.to_string()))?;
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let stem = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        (parse_json(&bytes)?, Source::Dir(dir), stem)
    };
    match sniff(&json) {
        Some(Format::LibrePanel) => libre_panel(&json, &src, &name),
        Some(Format::Bezel) => bezel(&json, &src, &name),
        _ => Err(ConvertError::NotTheme),
    }
}

// ---------------------------------------------------------------------- gemeinsame Helfer

fn num(v: &Value, k: &str, d: f64) -> f64 {
    v[k].as_f64().unwrap_or(d)
}

fn f(v: &Value, k: &str, d: f32) -> f32 {
    num(v, k, d as f64) as f32
}

fn canvas_size(w: f64, h: f64) -> Result<(u32, u32), ConvertError> {
    let ok = |x: f64| x.is_finite() && (16.0..=de_theme::package::MAX_CANVAS as f64).contains(&x);
    if !ok(w) || !ok(h) {
        return Err(ConvertError::Canvas(w as i64, h as i64));
    }
    Ok((w.round() as u32, h.round() as u32))
}

/// `#rgb`, `#rrggbb`, `#rrggbbaa` → RGBA.
fn hex_color(s: &str) -> Option<[u8; 4]> {
    let h = s.trim().strip_prefix('#')?;
    if !h.is_ascii() {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        3 => {
            let c = |i: usize| {
                u8::from_str_radix(h.get(i..i + 1)?, 16)
                    .ok()
                    .map(|x| x * 17)
            };
            Some([c(0)?, c(1)?, c(2)?, 255])
        }
        6 => Some([b(0)?, b(2)?, b(4)?, 255]),
        8 => Some([b(0)?, b(2)?, b(4)?, b(6)?]),
        _ => None,
    }
}

fn with_opacity(mut c: [u8; 4], opacity: f32) -> [u8; 4] {
    c[3] = (c[3] as f32 * opacity.clamp(0.0, 1.0)).round() as u8;
    c
}

fn hex(c: [u8; 4]) -> String {
    crate::colors::hex(c)
}

fn font_bold(name: &str, weight: Option<f64>) -> bool {
    let n = name.to_ascii_lowercase();
    weight.is_some_and(|w| w >= 600.0)
        || n.contains("bold")
        || n.contains("semibold")
        || n.contains("black")
}

/// `builtin:Barlow-SemiBold` → `Barlow`, `BarlowCondensed-Medium` → `Barlow Condensed`.
fn family_of(font: &str) -> String {
    let n = font.strip_prefix("builtin:").unwrap_or(font);
    let base = n.split('-').next().unwrap_or(n);
    let mut out = String::new();
    for (i, ch) in base.chars().enumerate() {
        if i > 0 && ch.is_ascii_uppercase() && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// strftime-Muster → nächstes feste Muster. `false`: nicht genau gleich.
fn clock_format(p: &str) -> (ClockFormat, bool) {
    let has = |s: &str| p.contains(s);
    let time = has("%H") || has("%I") || has("%M") || has("%X") || has("%R") || has("%T");
    if time {
        let secs = has("%S") || has("%T") || has("%X");
        let exact = matches!(p.trim(), "%H:%M" | "%H:%M:%S" | "%R" | "%T");
        return (
            if secs {
                ClockFormat::TimeSeconds
            } else {
                ClockFormat::Time
            },
            exact,
        );
    }
    match p.trim() {
        "%A" => (ClockFormat::Weekday, true),
        "%d.%m.%Y" | "%Y-%m-%d" | "%x" | "%F" => (ClockFormat::DateShort, true),
        _ if has("%A") && !has("%B") && !has("%b") && !has("%d") && !has("%e") => {
            (ClockFormat::Weekday, false)
        }
        _ if has("%B") || has("%b") || has("%a") => (ClockFormat::DateLong, false),
        _ => (ClockFormat::DateShort, false),
    }
}

fn lost_reason(kind: &str) -> (String, String) {
    (
        format!("„{kind}“ gibt es in Display Engine nicht"),
        format!("\"{kind}\" does not exist in Display Engine"),
    )
}

fn r(de: &str, en: &str) -> (String, String) {
    (de.into(), en.into())
}

// ---------------------------------------------------------------------- libre-panel

/// libre-panel-Sensor → Display-Engine-Sensor. `Err`: Grund, warum er fehlt.
fn lp_sensor(key: &str) -> Result<(String, bool), (String, String)> {
    let exact = |s: &str| Ok((s.to_string(), true));
    let near = |s: &str| Ok((s.to_string(), false));
    match key {
        "cpu.load" | "gpu.load" | "gpu.temp" | "gpu.power" | "mem.load" | "mem.used"
        | "mem.total" | "net.down" | "net.up" => exact(key),
        "cpu.freq" => exact("cpu.clock"),
        "gpu.freq" => exact("gpu.clock"),
        "gpu.fan" => exact("gpu.fan.rpm"),
        "gpu.fan.percent" => exact("gpu.fan"),
        "gpu.mem.used" => exact("gpu.vram.used"),
        "gpu.mem.total" => exact("gpu.vram.total"),
        "sys.uptime" => exact("uptime"),
        "disk.load" | "disk.used" | "disk.total" => near(&format!("disk.C.{}", &key[5..])),
        // Braucht den PawnIO-Treiber; als angenähert gemeldet, damit der Hinweis sichtbar ist.
        "cpu.temp" => near("cpu.temp"),
        k => {
            let p: Vec<&str> = k.split('.').collect();
            match p.as_slice() {
                ["cpu", "core", n, "load"] if n.parse::<u32>().is_ok() => exact(k),
                _ => Err((
                    format!("Messwert „{k}“ gibt es in Display Engine nicht"),
                    format!("there is no \"{k}\" reading in Display Engine"),
                )),
            }
        }
    }
}

struct Lp<'a> {
    b: Builder,
    palette: BTreeMap<String, String>,
    default_font: String,
    switches: BTreeMap<String, bool>,
    src: &'a Source,
}

impl Lp<'_> {
    fn color(&self, v: &Value, d: [u8; 4]) -> [u8; 4] {
        let Some(s) = v.as_str() else { return d };
        let s = match s.strip_prefix('@') {
            Some(name) => match self.palette.get(name) {
                Some(c) => c.as_str(),
                None => return d,
            },
            None => s,
        };
        hex_color(s).unwrap_or(d)
    }

    /// `needs`: Schalter auswerten; Sensor-Bedingungen gelten als erfüllt (angenähert).
    fn needs(&self, w: &Value, why: &mut Vec<(String, String)>) -> bool {
        let Some(n) = w["needs"].as_str() else {
            return true;
        };
        let mut show = true;
        for cond in n.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            let (neg, c) = match cond.strip_prefix('!') {
                Some(c) => (true, c.trim()),
                None => (false, cond),
            };
            if let Some(sw) = c.strip_prefix("switch.") {
                let on = self.switches.get(sw).copied().unwrap_or(false);
                show &= on != neg;
            } else {
                why.push((
                    format!("wird immer gezeigt (Bedingung „{cond}“ nicht übernommen)"),
                    format!("always shown (condition \"{cond}\" not kept)"),
                ));
            }
        }
        show
    }

    fn style(
        &mut self,
        w: &Value,
        default_color: [u8; 4],
        why: &mut Vec<(String, String)>,
    ) -> (de_theme::model::TextStyle, Align, f32) {
        let font = w["font"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.default_font)
            .to_string();
        let px = f(w, "font_size", 24.0).max(1.0);
        let align = match w["align"].as_str() {
            Some("center") => Align::Center,
            Some("right") => Align::Right,
            _ => Align::Left,
        };
        let color = with_opacity(self.color(&w["color"], [255; 4]), f(w, "opacity", 1.0));
        let color = if w["color"].is_null() {
            default_color
        } else {
            color
        };
        let mut st = if let Some(file) = font.strip_prefix("builtin:").is_none().then_some(&font)
            && (file.ends_with(".ttf") || file.ends_with(".otf"))
            && let Some(bytes) = self.src.read(file)
            && ab_glyph::FontVec::try_from_vec(bytes.clone()).is_ok()
            && let Ok(a) = de_theme::edit::import_asset(&mut self.b.pkg, file, bytes)
        {
            de_theme::model::TextStyle {
                font: a,
                bold: false,
                size: self.b.size(px),
                color: hex(color),
                align,
                gdi: false,
                gradient: String::new(),
                gradient_dir: 0,
            }
        } else {
            self.b.style(
                &family_of(&font),
                font_bold(&font, None),
                px,
                color,
                align,
                why,
            )
        };
        if w["uppercase"].as_bool() == Some(true) {
            why.push(r("Großschreibung nicht übernommen", "capitals not kept"));
        }
        st.align = align;
        (st, align, px)
    }

    fn effects(w: &Value, why: &mut Vec<(String, String)>) {
        if f(w, "rotate", 0.0) != 0.0 {
            why.push(r("Drehung nicht übernommen", "rotation not kept"));
        }
        if f(w, "glow", 0.0) > 0.0 || w["shadow"].is_string() {
            why.push(r(
                "Leuchten/Schatten nicht übernommen",
                "glow/shadow not kept",
            ));
        }
        if w["finish"].is_string() {
            why.push(r(
                "Oberflächeneffekt nicht übernommen",
                "finish effect not kept",
            ));
        }
    }

    fn widget(&mut self, w: &Value) {
        let kind = w["type"].as_str().unwrap_or("?");
        let id = w["id"].as_str().unwrap_or(kind).to_string();
        let label = format!("{kind} „{id}“");
        if w["visible"].as_bool() == Some(false) {
            self.b
                .report
                .lost(label, "ausgeblendet", "hidden in the original");
            return;
        }
        let mut why = Vec::new();
        if !self.needs(w, &mut why) {
            self.b.report.lost(
                label,
                "nur bei ausgeschaltetem Schalter des Themes sichtbar",
                "only shown with a theme switch off",
            );
            return;
        }
        Self::effects(w, &mut why);
        let (x, y) = (f(w, "x", 0.0), f(w, "y", 0.0));
        let (ww, hh) = (f(w, "w", 0.0), f(w, "h", 0.0));
        let layer = match kind {
            "rect" => {
                let c = with_opacity(self.color(&w["color"], [0, 0, 0, 0]), f(w, "opacity", 1.0));
                if w["outline"].is_string() && f(w, "outline_width", 0.0) > 0.0 {
                    why.push(r("Umrandung nicht übernommen", "outline not kept"));
                }
                if w["color2"].is_string() || w["gradient"].is_array() {
                    why.push(r(
                        "Verlauf als einfarbige Fläche",
                        "gradient as a solid fill",
                    ));
                }
                Some(Layer::Rect {
                    rect: self.b.rect(x, y, ww, hh),
                    color: hex(c),
                    radius: f(w, "radius", 0.0) / self.b.h,
                })
            }
            "text" => {
                let text = w["text"].as_str().unwrap_or("").to_string();
                let (style, align, px) = self.style(w, [255; 4], &mut why);
                if text.contains('\n') {
                    why.push(r(
                        "mehrzeilig: nur als eine Zeile",
                        "multi-line: as one line",
                    ));
                }
                Some(Layer::Text {
                    rect: self.b.text_rect(x, y, px, align, 1.25),
                    text: text.replace('\n', " "),
                    style,
                })
            }
            "clock" => {
                let p = w["format"].as_str().unwrap_or("%H:%M");
                let (format, exact) = clock_format(p);
                if !exact {
                    why.push((
                        format!("Muster „{p}“ durch festes Muster ersetzt"),
                        format!("pattern \"{p}\" replaced by a fixed one"),
                    ));
                }
                if w["timezone"].as_str().is_some_and(|t| !t.is_empty()) {
                    why.push(r(
                        "Zeitzone: Ortszeit dieses PCs",
                        "time zone: this PC's local time",
                    ));
                }
                let (style, align, px) = self.style(w, [255; 4], &mut why);
                Some(Layer::Clock {
                    rect: self.b.text_rect(x, y, px, align, 1.25),
                    format,
                    style,
                })
            }
            "metric" => match lp_sensor(w["sensor"].as_str().unwrap_or("")) {
                Ok((sensor, exact)) => {
                    if !exact {
                        why.push(r(
                            "Laufwerk C: statt Systemlaufwerk",
                            "drive C: instead of the system drive",
                        ));
                    }
                    let fmt = w["format"].as_str().unwrap_or("{value}{unit}");
                    let unit =
                        fmt.contains("{unit}") || fmt.contains(":bytes") || fmt.contains(":rate");
                    let (vf, same) = value_format(&sensor, unit);
                    if !same || fmt.contains("{label}") {
                        why.push((
                            format!("Zahlenformat „{fmt}“ angenähert"),
                            format!("number format \"{fmt}\" approximated"),
                        ));
                    }
                    let (prefix, suffix) = match fmt.find("{value") {
                        Some(i) => {
                            let end = fmt[i..].find('}').map_or(fmt.len(), |e| i + e + 1);
                            (
                                fmt[..i].replace("{label}", ""),
                                fmt[end..].replace("{unit}", "").replace("{label}", ""),
                            )
                        }
                        None => (String::new(), String::new()),
                    };
                    let (style, align, px) = self.style(w, [255; 4], &mut why);
                    Some(Layer::Sensor {
                        rect: self.b.text_rect(x, y, px, align, 1.25),
                        sensor,
                        format: vf,
                        prefix,
                        suffix,
                        style,
                    })
                }
                Err(reason) => {
                    self.b.report.lost(label, &reason.0, &reason.1);
                    return;
                }
            },
            "bar" | "gauge" | "graph" => {
                let key = w["sensor"].as_str().unwrap_or("");
                let (sensor, _) = match lp_sensor(key) {
                    Ok(s) => s,
                    Err(reason) => {
                        self.b.report.lost(label, &reason.0, &reason.1);
                        return;
                    }
                };
                let (dmin, dmax) = range_of(&sensor);
                let min = w["min"].as_f64().unwrap_or(dmin);
                let max = w["max"].as_f64().unwrap_or_else(|| {
                    why.push(r(
                        "automatischer Bereich: fester Bereich",
                        "automatic range: fixed range",
                    ));
                    dmax
                });
                let color = hex(self.color(&w["color"], [46, 230, 214, 255]));
                let track = hex(self.color(&w["background"], [255, 255, 255, 34]));
                if w["color2"].is_string() || w["color_rules"].is_array() {
                    why.push(r(
                        "Farbverlauf/Farbregeln: eine Farbe",
                        "gradient/colour rules: one colour",
                    ));
                }
                match kind {
                    "bar" => {
                        if w["segments"].as_f64().is_some_and(|s| s > 0.0) {
                            why.push(r(
                                "Segmente als durchgehender Balken",
                                "segments as a solid bar",
                            ));
                        }
                        let dir = w["direction"].as_str().unwrap_or("");
                        Some(Layer::Bar {
                            rect: self.b.rect(x, y, ww, hh),
                            sensor,
                            min,
                            max,
                            color,
                            background: track,
                            radius: f(w, "radius", 0.0) / self.b.h,
                            vertical: matches!(dir, "up" | "down" | "vertical"),
                        })
                    }
                    "gauge" => {
                        // libre-panel: Grad im Uhrzeigersinn ab 3 Uhr; Display Engine: ab 12 Uhr.
                        let s = f(w, "start_angle", 135.0);
                        let e = f(w, "end_angle", 405.0);
                        let mut start = (s + 90.0).rem_euclid(360.0);
                        if start > 180.0 {
                            start -= 360.0;
                        }
                        if f(w, "ticks", 0.0) > 0.0 {
                            why.push(r("Skalenstriche nicht übernommen", "ticks not kept"));
                        }
                        Some(Layer::Ring {
                            rect: self.b.rect(x, y, ww, hh),
                            sensor,
                            min,
                            max,
                            color,
                            background: track,
                            thickness: f(w, "thickness", 12.0) / self.b.h,
                            start,
                            sweep: (e - s).clamp(1.0, 360.0),
                        })
                    }
                    _ => Some(Layer::Graph {
                        rect: self.b.rect(x, y, ww, hh),
                        sensor,
                        min,
                        max,
                        color,
                        points: num(w, "history", 60.0).clamp(2.0, 600.0) as u32,
                    }),
                }
            }
            "image" => {
                let srcp = w["src"].as_str().unwrap_or("");
                match self.src.read(srcp).and_then(|b| self.b.image(srcp, &b)) {
                    Some((src, _, _)) => {
                        if f(w, "radius", 0.0) > 0.0 || f(w, "blur", 0.0) > 0.0 {
                            why.push(r(
                                "Rundung/Unschärfe nicht übernommen",
                                "rounding/blur not kept",
                            ));
                        }
                        Some(Layer::Image {
                            rect: self.b.rect(x, y, ww, hh),
                            src,
                            cover: w["fit"].as_str() == Some("cover"),
                        })
                    }
                    None => {
                        self.b.report.lost(
                            label,
                            "Bild fehlt, ist kaputt oder liegt außerhalb des Theme-Ordners",
                            "image missing, damaged or outside the theme folder",
                        );
                        return;
                    }
                }
            }
            other => {
                let (de, en) = lost_reason(other);
                self.b.report.lost(label, &de, &en);
                return;
            }
        };
        if let Some(l) = layer {
            if self.b.push(l) {
                self.b.result(&label, why);
            } else {
                self.b
                    .report
                    .lost(label, "zu viele Ebenen", "too many layers");
            }
        }
    }
}

fn libre_panel(v: &Value, src: &Source, stem: &str) -> Result<Imported, ConvertError> {
    let d = &v["display"];
    let (w, h) = canvas_size(num(d, "width", 0.0), num(d, "height", 0.0))?;
    let name = v["name"].as_str().unwrap_or(stem).to_string();
    let mut b = Builder::new(w, h, &name);
    if let Some(a) = v["author"].as_str() {
        b.pkg.theme.meta.author = a.into();
    }
    if let Some(l) = v["license"].as_str() {
        b.pkg.theme.meta.license = l.into();
    }
    b.pkg.theme.canvas.refresh_ms = num(v, "refresh_ms", 1000.0).clamp(250.0, 60_000.0) as u32;
    let palette = v["palette"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, c)| c.as_str().map(|c| (k.clone(), c.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let switches = v["switches"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, s)| (k.clone(), s["on"].as_bool().unwrap_or(false)))
                .collect()
        })
        .unwrap_or_default();
    let mut lp = Lp {
        b,
        palette,
        default_font: v["font"].as_str().unwrap_or("Segoe UI").to_string(),
        switches,
        src,
    };

    // Hintergrund: Farbe, darüber ein Bild.
    let bg = &v["background"];
    let base = lp.color(&bg["color"], [0, 0, 0, 255]);
    lp.b.pkg.theme.canvas.background = hex([base[0], base[1], base[2], 255]);
    let mut bg_why = Vec::new();
    if bg["gradient"].is_array() {
        bg_why.push(r(
            "Verlauf: nur die Grundfarbe",
            "gradient: base colour only",
        ));
    }
    if bg["field"].is_object() {
        bg_why.push(r("Lichtfeld nicht übernommen", "light field not kept"));
    }
    if let Some(p) = bg["image"].as_str() {
        match src.read(p).and_then(|bytes| lp.b.image(p, &bytes)) {
            Some((s, _, _)) => {
                let full = Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                };
                lp.b.push(Layer::Image {
                    rect: full,
                    src: s,
                    cover: true,
                });
            }
            None => bg_why.push(r("Hintergrundbild fehlt", "background image missing")),
        }
    }
    lp.b.result("Hintergrund", bg_why);
    if v["widgets"].as_array().is_none() {
        return Err(ConvertError::NotTheme);
    }
    for wd in v["widgets"].as_array().into_iter().flatten() {
        lp.widget(wd);
    }
    if v["animation"].is_object() {
        lp.b.report.note(
            "Animationen (gleitende Werte, rollende Ziffern) gibt es nicht; Werte springen.",
            "Animations (gliding values, rolling digits) are not kept; values jump.",
        );
    }
    let (package, report) = lp.b.finish();
    Ok(Imported {
        package,
        report,
        format: Format::LibrePanel,
    })
}

// ---------------------------------------------------------------------- Bezel

fn bz_sensor(key: &str) -> Result<String, (String, String)> {
    Ok(match key {
        "cpu.usage" => "cpu.load",
        "cpu.frequency" => "cpu.clock",
        "gpu.usage" => "gpu.load",
        "gpu.temperature" => "gpu.temp",
        "gpu.power" => "gpu.power",
        "memory.percent" => "mem.load",
        "memory.used" => "mem.used",
        "memory.total" => "mem.total",
        "net.down" => "net.down",
        "net.up" => "net.up",
        "system.uptime" => "uptime",
        "cpu.temperature" => "cpu.temp",
        k => {
            return Err((
                format!("Messwert „{k}“ gibt es in Display Engine nicht"),
                format!("there is no \"{k}\" reading in Display Engine"),
            ));
        }
    }
    .to_string())
}

/// Farbe oder Verlauf (`{angle, stops}`) → eine Farbe.
fn bz_paint(v: &Value, why: &mut Vec<(String, String)>) -> Option<[u8; 4]> {
    if let Some(s) = v.as_str() {
        return hex_color(s);
    }
    let stops = v["stops"].as_array()?;
    if stops.len() > 1 {
        why.push(r("Verlauf als erste Farbe", "gradient as its first colour"));
    }
    stops.first()?.get(1)?.as_str().and_then(hex_color)
}

fn bezel(v: &Value, src: &Source, stem: &str) -> Result<Imported, ConvertError> {
    let (w, h) = canvas_size(
        num(&v["canvas"], "width", 0.0),
        num(&v["canvas"], "height", 0.0),
    )?;
    let name = v["name"].as_str().unwrap_or(stem).to_string();
    let mut b = Builder::new(w, h, &name);
    b.pkg.theme.canvas.refresh_ms =
        (num(v, "refreshSeconds", 1.0) * 1000.0).clamp(250.0, 60_000.0) as u32;
    let bg = &v["background"];
    let mut bg_why = Vec::new();
    match bg["type"].as_str() {
        Some("color") => {
            let c = bg["color"]
                .as_str()
                .and_then(hex_color)
                .unwrap_or([0, 0, 0, 255]);
            b.pkg.theme.canvas.background = hex([c[0], c[1], c[2], 255]);
        }
        Some("image") => {
            let p = bg["asset"].as_str().unwrap_or("");
            match src.read(p).and_then(|bytes| b.image(p, &bytes)) {
                Some((s, _, _)) => {
                    b.push(Layer::Image {
                        rect: Rect {
                            x: 0.0,
                            y: 0.0,
                            w: 1.0,
                            h: 1.0,
                        },
                        src: s,
                        cover: bg["fit"].as_str() == Some("cover"),
                    });
                }
                None => bg_why.push(r("Hintergrundbild fehlt", "background image missing")),
            }
        }
        Some("video") => {
            bg_why.push(r(
                "Video-Hintergrund: nur das Standbild",
                "video background: still only",
            ));
            if let Some(p) = bg["poster"].as_str()
                && let Some((s, _, _)) = src.read(p).and_then(|bytes| b.image(p, &bytes))
            {
                b.push(Layer::Image {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: 1.0,
                        h: 1.0,
                    },
                    src: s,
                    cover: true,
                });
            }
        }
        _ => bg_why.push(r("unbekannter Hintergrund", "unknown background")),
    }
    b.result("Hintergrund", bg_why);
    let elements = v["elements"].as_array().ok_or(ConvertError::NotTheme)?;
    for e in elements {
        let k = &e["kind"];
        let kind = k["type"].as_str().unwrap_or("?");
        let label = format!(
            "{kind} „{}“",
            e["name"].as_str().unwrap_or(&e["id"].to_string())
        );
        if e["visible"].as_bool() == Some(false) {
            b.report
                .lost(label, "ausgeblendet", "hidden in the original");
            continue;
        }
        let fr = &e["frame"];
        let (x, y, fw, fh) = (
            f(fr, "x", 0.0),
            f(fr, "y", 0.0),
            f(fr, "width", 1.0),
            f(fr, "height", 1.0),
        );
        let rect = b.rect(x, y, fw, fh);
        let opacity = f(e, "opacity", 1.0);
        let mut why = Vec::new();
        let sensor_of = |k: &Value| bz_sensor(k["binding"]["key"].as_str().unwrap_or(""));
        let range = |k: &Value| {
            (
                num(&k["binding"], "min", 0.0),
                num(&k["binding"], "max", 100.0),
            )
        };
        let layer = match kind {
            "shape" => {
                let c = bz_paint(&k["fill"], &mut why).unwrap_or([0, 0, 0, 0]);
                if f(k, "strokeWidth", 0.0) > 0.0 {
                    why.push(r("Umrandung nicht übernommen", "outline not kept"));
                }
                let radius = if k["shape"].as_str() == Some("ellipse") {
                    if (fw - fh).abs() > 0.5 {
                        why.push(r(
                            "Ellipse als abgerundetes Rechteck",
                            "ellipse as a rounded rectangle",
                        ));
                    }
                    fw.min(fh) / 2.0
                } else {
                    f(k, "radius", 0.0)
                };
                Some(Layer::Rect {
                    rect,
                    color: hex(with_opacity(c, opacity)),
                    radius: radius / b.h,
                })
            }
            "text" => {
                let st = &k["style"];
                let px = f(st, "size", 24.0).max(1.0);
                let align = match st["align"].as_str() {
                    Some("center") => Align::Center,
                    Some("right") => Align::Right,
                    _ => Align::Left,
                };
                let color = with_opacity(
                    bz_paint(&st["paint"], &mut why).unwrap_or([255; 4]),
                    opacity,
                );
                let fam = st["font"]["family"].as_str().unwrap_or("Inter").to_string();
                let style = b.style(
                    &fam,
                    font_bold(&fam, st["font"]["weight"].as_f64()),
                    px,
                    color,
                    align,
                    &mut why,
                );
                // Display Engine setzt Text senkrecht mittig ins Rechteck.
                let line = px * 1.25;
                let ty = match st["valign"].as_str() {
                    Some("top") => y,
                    Some("bottom") => y + fh - line,
                    _ => y + (fh - line) / 2.0,
                };
                let trect = b.rect(x, ty, fw, line);
                let c = &k["content"];
                match c["type"].as_str() {
                    Some("static") => Some(Layer::Text {
                        rect: trect,
                        text: c["text"].as_str().unwrap_or("").replace('\n', " "),
                        style,
                    }),
                    Some("clock") => {
                        let p = c["pattern"].as_str().unwrap_or("%H:%M");
                        let (format, exact) = clock_format(p);
                        if !exact {
                            why.push((
                                format!("Muster „{p}“ durch festes Muster ersetzt"),
                                format!("pattern \"{p}\" replaced by a fixed one"),
                            ));
                        }
                        Some(Layer::Clock {
                            rect: trect,
                            format,
                            style,
                        })
                    }
                    Some("sensor") => match bz_sensor(c["key"].as_str().unwrap_or("")) {
                        Ok(sensor) => {
                            let show_unit = c["format"]["showUnit"].as_bool().unwrap_or(true);
                            let (vf, same) = value_format(&sensor, show_unit);
                            if !same {
                                why.push(r(
                                    "Zahlenformat angenähert",
                                    "number format approximated",
                                ));
                            }
                            Some(Layer::Sensor {
                                rect: trect,
                                sensor,
                                format: vf,
                                prefix: c["prefix"].as_str().unwrap_or("").into(),
                                suffix: c["suffix"].as_str().unwrap_or("").into(),
                                style,
                            })
                        }
                        Err(reason) => {
                            b.report.lost(label, &reason.0, &reason.1);
                            continue;
                        }
                    },
                    _ => None,
                }
            }
            "image" => {
                let p = k["asset"].as_str().unwrap_or("");
                match src.read(p).and_then(|bytes| b.image(p, &bytes)) {
                    Some((s, _, _)) => Some(Layer::Image {
                        rect,
                        src: s,
                        cover: k["fit"].as_str() == Some("cover"),
                    }),
                    None => {
                        b.report.lost(
                            label,
                            "Bild fehlt oder ist kaputt",
                            "image missing or damaged",
                        );
                        continue;
                    }
                }
            }
            "bar" | "ring" | "graph" => match sensor_of(k) {
                Ok(sensor) => {
                    let (min, max) = range(k);
                    match kind {
                        "bar" => {
                            let color = hex(bz_paint(&k["fill"], &mut why).unwrap_or([255; 4]));
                            let track =
                                hex(bz_paint(&k["track"], &mut why).unwrap_or([255, 255, 255, 34]));
                            if k["segments"].is_object() {
                                why.push(r(
                                    "Segmente als durchgehender Balken",
                                    "segments as a solid bar",
                                ));
                            }
                            let dir = k["direction"].as_str().unwrap_or("leftToRight");
                            if matches!(dir, "rightToLeft" | "topToBottom") {
                                why.push(r("Füllrichtung umgekehrt", "fill direction reversed"));
                            }
                            Some(Layer::Bar {
                                rect,
                                sensor,
                                min,
                                max,
                                color,
                                background: track,
                                radius: f(k, "radius", 0.0) / b.h,
                                vertical: matches!(dir, "bottomToTop" | "topToBottom"),
                            })
                        }
                        "ring" => {
                            let color = hex(bz_paint(&k["fill"], &mut why).unwrap_or([255; 4]));
                            let track =
                                hex(bz_paint(&k["track"], &mut why).unwrap_or([255, 255, 255, 34]));
                            let sweep = f(k, "sweep", 270.0).clamp(1.0, 360.0);
                            let mut start = f(k, "startAngle", -135.0);
                            if k["clockwise"].as_bool() == Some(false) {
                                why.push(r("füllt im Uhrzeigersinn", "fills clockwise"));
                                start -= sweep;
                            }
                            Some(Layer::Ring {
                                rect,
                                sensor,
                                min,
                                max,
                                color,
                                background: track,
                                thickness: f(k, "thickness", 12.0) / b.h,
                                start,
                                sweep,
                            })
                        }
                        _ => {
                            if k["autoscale"].as_bool() == Some(true) {
                                why.push(r(
                                    "automatischer Bereich: fester Bereich",
                                    "automatic range: fixed range",
                                ));
                            }
                            if k["style"].as_str() == Some("bars") {
                                why.push(r("Säulen als Linie", "bars as a line"));
                            }
                            Some(Layer::Graph {
                                rect,
                                sensor,
                                min,
                                max,
                                color: hex(k["color"]
                                    .as_str()
                                    .and_then(hex_color)
                                    .unwrap_or([255; 4])),
                                points: num(k, "history", 60.0).clamp(2.0, 600.0) as u32,
                            })
                        }
                    }
                }
                Err(reason) => {
                    b.report.lost(label, &reason.0, &reason.1);
                    continue;
                }
            },
            other => {
                let (de, en) = lost_reason(other);
                b.report.lost(label, &de, &en);
                continue;
            }
        };
        match layer {
            Some(l) => {
                if b.push(l) {
                    b.result(&label, why)
                } else {
                    b.report.lost(label, "zu viele Ebenen", "too many layers")
                }
            }
            None => b
                .report
                .lost(label, "unbekannter Inhalt", "unknown content"),
        }
    }
    let (package, report) = b.finish();
    Ok(Imported {
        package,
        report,
        format: Format::Bezel,
    })
}

/// Für Tests des Exports: libre-panel-Sensor → Display Engine.
#[cfg(test)]
pub(crate) fn lp_sensor_pub(key: &str) -> Option<String> {
    lp_sensor(key).ok().map(|(s, _)| s)
}

/// Für Tests des Exports: Bezel-Sensor → Display Engine.
#[cfg(test)]
pub(crate) fn bz_sensor_pub(key: &str) -> Option<String> {
    bz_sensor(key).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Status;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("de-json-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn libre_panel_widgets_are_mapped() {
        let d = tmp("lp");
        std::fs::write(
            d.join("theme.json"),
            r##"{"format":"libre-panel-theme/1","name":"T","display":{"width":480,"height":320},
            "palette":{"bg":"#102030","a":"#ff0000"},"switches":{"frames":{"on":false}},
            "background":{"color":"@bg","image":"../geheim.png"},
            "widgets":[
             {"type":"clock","id":"c","x":240,"y":10,"format":"%H:%M","font_size":48,"align":"center","color":"@a"},
             {"type":"metric","id":"m","x":10,"y":100,"sensor":"cpu.load","format":"CPU {value:.0f}{unit}"},
             {"type":"metric","id":"t","x":10,"y":140,"sensor":"cpu.temp"},
             {"type":"gauge","id":"g","x":0,"y":0,"w":100,"h":100,"sensor":"gpu.load","thickness":10},
             {"type":"rect","id":"f","x":0,"y":0,"w":10,"h":10,"needs":"switch.frames"},
             {"type":"weather","id":"w","x":0,"y":0},
             {"type":"image","id":"i","x":0,"y":0,"w":5,"h":5,"src":"C:/Windows/win.ini"}
            ]}"##,
        )
        .unwrap();
        let im = crate::import(&d).unwrap();
        assert_eq!(im.format, Format::LibrePanel);
        let t = &im.package.theme;
        assert_eq!((t.canvas.width, t.canvas.height), (480, 320));
        assert_eq!(t.canvas.background, "#102030");
        match &*t.layers[0] {
            Layer::Clock { style, format, .. } => {
                assert_eq!(*format, ClockFormat::Time);
                assert_eq!(style.color, "#ff0000");
                assert_eq!(style.align, Align::Center);
            }
            l => panic!("{l:?}"),
        }
        match &*t.layers[1] {
            Layer::Sensor { sensor, prefix, .. } => {
                assert_eq!(sensor, "cpu.load");
                assert_eq!(prefix, "CPU ");
            }
            l => panic!("{l:?}"),
        }
        match &*t.layers[2] {
            Layer::Sensor { sensor, .. } => assert_eq!(sensor, "cpu.temp"),
            l => panic!("{l:?}"),
        }
        match &*t.layers[3] {
            // 135° ab 3 Uhr = -135° ab 12 Uhr, 270° Umfang.
            Layer::Ring { start, sweep, .. } => assert_eq!((*start, *sweep), (-135.0, 270.0)),
            l => panic!("{l:?}"),
        }
        assert_eq!(t.layers.len(), 4);
        let lost: Vec<&str> = im
            .report
            .entries
            .iter()
            .filter(|e| e.status == Status::Lost)
            .map(|e| e.element.as_str())
            .collect();
        assert_eq!(lost, ["rect „f“", "weather „w“", "image „i“"]);
        // Hintergrundbild außerhalb des Ordners wird nicht gelesen.
        assert!(im.package.assets.is_empty());
    }

    #[test]
    fn bezel_zip_is_read_with_assets() {
        let d = tmp("bz");
        let png = {
            let mut v = Vec::new();
            image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]))
                .write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png)
                .unwrap();
            v
        };
        let theme = r##"{"schema":1,"name":"Z","canvas":{"width":320,"height":240},
          "background":{"type":"image","asset":"assets/bg.png","fit":"cover"},
          "elements":[
           {"id":1,"name":"Zeit","frame":{"x":0,"y":0,"width":320,"height":80},"opacity":1,"visible":true,
            "kind":{"type":"text","content":{"type":"clock","pattern":"%H:%M"},
             "style":{"font":{"family":"Segoe UI","weight":700},"size":40,"paint":"#ffffffff","align":"center","valign":"middle"}}},
           {"id":2,"name":"Ring","frame":{"x":0,"y":80,"width":100,"height":100},"opacity":1,"visible":true,
            "kind":{"type":"ring","binding":{"key":"cpu.usage","min":0,"max":100},"startAngle":-150,"sweep":120,
             "thickness":18,"clockwise":true,"fill":{"angle":0,"stops":[[0,"#22d3eeff"],[1,"#6366f1ff"]]},"track":"#ffffff14"}},
           {"id":3,"name":"Nadel","frame":{"x":0,"y":0,"width":1,"height":1},"opacity":1,"visible":true,
            "kind":{"type":"needle","binding":{"key":"cpu.usage"}}}
          ]}"##;
        let zpath = d.join("t.bezeltheme");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zpath).unwrap());
            let o = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            z.start_file("theme.json", o).unwrap();
            std::io::Write::write_all(&mut z, theme.as_bytes()).unwrap();
            z.start_file("assets/bg.png", o).unwrap();
            std::io::Write::write_all(&mut z, &png).unwrap();
            z.start_file("../boese.txt", o).unwrap();
            std::io::Write::write_all(&mut z, b"x").unwrap();
            z.finish().unwrap();
        }
        let im = crate::import(&zpath).unwrap();
        assert_eq!(im.format, Format::Bezel);
        let t = &im.package.theme;
        assert!(matches!(*t.layers[0], Layer::Image { cover: true, .. }));
        assert!(matches!(*t.layers[1], Layer::Clock { .. }));
        match &*t.layers[2] {
            Layer::Ring {
                start,
                sweep,
                sensor,
                color,
                ..
            } => {
                assert_eq!((*start, *sweep), (-150.0, 120.0));
                assert_eq!(sensor, "cpu.load");
                assert_eq!(color, "#22d3ee");
            }
            l => panic!("{l:?}"),
        }
        let (_, approx, lost) = im.report.counts();
        assert_eq!((approx, lost), (1, 1));
        assert_eq!(im.package.assets.len(), 1);
    }

    #[test]
    fn rejects_unknown_json_and_bad_canvas() {
        let d = tmp("bad");
        std::fs::write(d.join("theme.json"), r#"{"hello":1}"#).unwrap();
        assert_eq!(crate::import(&d).err(), Some(ConvertError::Unknown));
        assert_eq!(import(&d).err(), Some(ConvertError::NotTheme));
        std::fs::write(
            d.join("theme.json"),
            r#"{"format":"libre-panel-theme/1","display":{"width":99999,"height":2},"widgets":[]}"#,
        )
        .unwrap();
        assert!(matches!(
            crate::import(&d).err(),
            Some(ConvertError::Canvas(..))
        ));
        assert_eq!(clock_format("%A · %d %B").0, ClockFormat::DateLong);
        assert_eq!(clock_format("%H:%M:%S"), (ClockFormat::TimeSeconds, true));
        assert_eq!(
            family_of("builtin:BarlowCondensed-Medium"),
            "Barlow Condensed"
        );
        assert_eq!(hex_color("#abc"), Some([0xaa, 0xbb, 0xcc, 255]));
    }
}
