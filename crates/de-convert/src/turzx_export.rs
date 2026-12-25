// SPDX-License-Identifier: GPL-3.0-or-later
//! Export als TURZX-Theme (`.turtheme`, TURZX-App 4.2.1.3).
//!
//! Aufbau und Feldnamen stammen aus echten Theme-Dateien dieser App-Version (siehe
//! [`crate::turzx_classes`]). Geschrieben wird ein eigener, kleiner NRBF-Schreiber.
//!
//! So wird umgerechnet:
//! - Alles, was sich nicht bewegt (Hintergrund, Bilder, feste Texte, Flächen), wird zu Bildern
//!   gerendert. Jede zusammenhängende Gruppe solcher Ebenen wird ein eigenes, zugeschnittenes
//!   Bild an ihrer Stelle, damit die Reihenfolge der Ebenen erhalten bleibt.
//! - Sensorwerte, Uhrzeit und Datum, Balken und Ringe werden echte TURZX-Elemente.
//! - Videos erscheinen als Standbild, Verläufe gehen verloren (Bericht).

use crate::ConvertError;
use crate::report::{Report, Status};
use crate::turzx_classes::{self as cls, ClassDef, Kind, LIBS, Lib};
use de_theme::Package;
use de_theme::model::{Align, ClockFormat, Layer, LayerEntry, TextStyle, ValueFormat};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::rc::Rc;

// ------------------------------------------------------------------------- NRBF schreiben

/// Wert eines Feldes.
enum V {
    Bool(bool),
    Num(f64),
    Str(String),
    Null,
    /// Objekt, auf das verwiesen wird (gleiches `Rc` = gleiches Objekt in der Datei).
    Obj(Rc<Obj>),
    /// Werttyp, der direkt im Feld steht (`Color`).
    Inline(Obj),
    Bytes(Vec<u8>),
    Strs(Vec<String>),
    Items(Vec<Rc<Obj>>),
}

struct Obj {
    class: &'static ClassDef,
    vals: Vec<(&'static str, V)>,
}

/// Kurzname eines Feldes: ohne `GraphItem+` und ohne `<…>k__BackingField`.
fn short(name: &str) -> &str {
    let n = name.strip_prefix("GraphItem+").unwrap_or(name);
    n.strip_prefix('<')
        .and_then(|n| n.strip_suffix(">k__BackingField"))
        .unwrap_or(n)
}

impl Obj {
    fn new(class: &'static ClassDef) -> Self {
        Self {
            class,
            vals: Vec::new(),
        }
    }

    /// Feld setzen (Kurzname; gilt für alle Felder mit diesem Kurznamen).
    fn set(mut self, name: &'static str, v: V) -> Self {
        debug_assert!(
            self.class.members.iter().any(|m| short(m.name) == name),
            "{} hat kein Feld {name}",
            self.class.name
        );
        self.vals.push((name, v));
        self
    }

    fn num(self, name: &'static str, n: impl Into<f64>) -> Self {
        self.set(name, V::Num(n.into()))
    }

    fn flag(self, name: &'static str, b: bool) -> Self {
        self.set(name, V::Bool(b))
    }

    fn text(self, name: &'static str, s: impl Into<String>) -> Self {
        self.set(name, V::Str(s.into()))
    }

    fn get(&self, member: &str) -> Option<&V> {
        let s = short(member);
        self.vals
            .iter()
            .rev()
            .find(|(n, _)| *n == s)
            .map(|(_, v)| v)
    }
}

fn lib_id(l: Lib) -> i32 {
    LIBS.iter().find(|x| x.0 == l).map_or(0, |x| x.1)
}

enum Pending {
    Obj(Rc<Obj>),
    Bytes(Vec<u8>),
    Strs(Vec<String>),
    Items(Vec<Rc<Obj>>),
}

struct Writer {
    out: Vec<u8>,
    next: i32,
    neg: i32,
    classes: HashMap<&'static str, i32>,
    shared: HashMap<*const Obj, i32>,
    queue: VecDeque<(i32, Pending)>,
}

impl Writer {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            next: 1,
            neg: 0,
            classes: HashMap::new(),
            shared: HashMap::new(),
            queue: VecDeque::new(),
        }
    }

    fn u8(&mut self, b: u8) {
        self.out.push(b);
    }
    fn i32(&mut self, n: i32) {
        self.out.extend_from_slice(&n.to_le_bytes());
    }
    fn lps(&mut self, s: &str) {
        let mut n = s.len();
        loop {
            let b = (n & 0x7f) as u8;
            n >>= 7;
            if n == 0 {
                self.u8(b);
                break;
            }
            self.u8(b | 0x80);
        }
        self.out.extend_from_slice(s.as_bytes());
    }
    fn id(&mut self) -> i32 {
        self.next += 1;
        self.next
    }

    fn prim(&mut self, code: u8, v: Option<&V>) {
        let n = match v {
            Some(V::Num(n)) => *n,
            Some(V::Bool(b)) => *b as u8 as f64,
            _ => 0.0,
        };
        match code {
            1 | 2 => self.u8(n as u8),
            6 => self.out.extend_from_slice(&n.to_le_bytes()),
            7 => self.out.extend_from_slice(&(n as i16).to_le_bytes()),
            8 => self.i32(n as i32),
            9 => self.out.extend_from_slice(&(n as i64).to_le_bytes()),
            11 => self.out.extend_from_slice(&(n as f32).to_le_bytes()),
            _ => unreachable!("Typ {code} kommt in den TURZX-Klassen nicht vor"),
        }
    }

    fn reference(&mut self, p: Pending) {
        let id = self.id();
        self.u8(9);
        self.i32(id);
        self.queue.push_back((id, p));
    }

    fn class(&mut self, id: i32, o: &Obj) {
        let c = o.class;
        if let Some(&meta) = self.classes.get(c.name) {
            self.u8(1);
            self.i32(id);
            self.i32(meta);
        } else {
            self.classes.insert(c.name, id);
            self.u8(if c.lib == Lib::Mscorlib { 4 } else { 5 });
            self.i32(id);
            self.lps(c.name);
            self.i32(c.members.len() as i32);
            for m in c.members {
                self.lps(m.name);
            }
            for m in c.members {
                self.u8(match m.kind {
                    Kind::Prim(_) => 0,
                    Kind::Str => 1,
                    Kind::SysClass(_) => 3,
                    Kind::Class(..) => 4,
                    Kind::StrArr => 6,
                    Kind::PrimArr(_) => 7,
                });
            }
            for m in c.members {
                match m.kind {
                    Kind::Prim(p) | Kind::PrimArr(p) => self.u8(p),
                    Kind::SysClass(n) => self.lps(n),
                    Kind::Class(n, l) => {
                        self.lps(n);
                        self.i32(lib_id(l));
                    }
                    Kind::Str | Kind::StrArr => {}
                }
            }
            if c.lib != Lib::Mscorlib {
                self.i32(lib_id(c.lib));
            }
        }
        for m in c.members {
            let v = o.get(m.name);
            match (m.kind, v) {
                (Kind::Prim(p), v) => self.prim(p, v),
                (_, Some(V::Str(s))) => {
                    let id = self.id();
                    self.u8(6);
                    self.i32(id);
                    self.lps(s);
                }
                (_, Some(V::Obj(r))) => {
                    let key = Rc::as_ptr(r);
                    if let Some(&id) = self.shared.get(&key) {
                        self.u8(9);
                        self.i32(id);
                    } else {
                        let id = self.id();
                        self.shared.insert(key, id);
                        self.u8(9);
                        self.i32(id);
                        self.queue.push_back((id, Pending::Obj(r.clone())));
                    }
                }
                (_, Some(V::Inline(s))) => {
                    self.neg -= 1;
                    let id = self.neg;
                    self.class(id, s);
                }
                (_, Some(V::Bytes(b))) => self.reference(Pending::Bytes(b.clone())),
                (_, Some(V::Strs(s))) => self.reference(Pending::Strs(s.clone())),
                (_, Some(V::Items(i))) => self.reference(Pending::Items(i.clone())),
                // Werttypen dürfen nicht fehlen: leere Farbe (Color.Empty).
                (Kind::Class("System.Drawing.Color", _), _) => {
                    self.neg -= 1;
                    let id = self.neg;
                    self.class(id, &color_empty());
                }
                _ => self.u8(10),
            }
        }
    }

    fn finish(mut self, root: Obj) -> Vec<u8> {
        // Kopf: Wurzel 1, Kopf -1, Version 1.0
        self.u8(0);
        self.i32(1);
        self.i32(-1);
        self.i32(1);
        self.i32(0);
        for (_, id, name) in LIBS {
            self.u8(12);
            self.i32(id);
            self.lps(name);
        }
        self.class(1, &root);
        while let Some((id, p)) = self.queue.pop_front() {
            match p {
                Pending::Obj(o) => self.class(id, &o),
                Pending::Bytes(b) => {
                    self.u8(15);
                    self.i32(id);
                    self.i32(b.len() as i32);
                    self.u8(2);
                    self.out.extend_from_slice(&b);
                }
                Pending::Strs(s) => {
                    self.u8(17);
                    self.i32(id);
                    self.i32(s.len() as i32);
                    for x in s {
                        let sid = self.id();
                        self.u8(6);
                        self.i32(sid);
                        self.lps(&x);
                    }
                }
                Pending::Items(items) => {
                    self.u8(7);
                    self.i32(id);
                    self.u8(0); // Single
                    self.i32(1);
                    self.i32(items.len() as i32);
                    self.u8(4); // Class
                    self.lps("UsbMonitorL.GraphItem");
                    self.i32(lib_id(Lib::Usb));
                    for o in items {
                        let oid = self.id();
                        self.shared.insert(Rc::as_ptr(&o), oid);
                        self.u8(9);
                        self.i32(oid);
                        self.queue.push_back((oid, Pending::Obj(o)));
                    }
                }
            }
        }
        self.u8(11);
        self.out
    }
}

// ------------------------------------------------------------------------ TURZX-Objekte

fn color_empty() -> Obj {
    Obj::new(&cls::COLOR)
        .set("name", V::Null)
        .num("value", 0)
        .num("knownColor", 0)
        .num("state", 0)
}

/// Farbe mit ARGB-Wert (`state` 2 = Wert gesetzt). Alpha steht bei Balken und Ringen extra.
fn color(c: [u8; 4]) -> V {
    let argb = (c[3] as u32) << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
    V::Inline(
        Obj::new(&cls::COLOR)
            .set("name", V::Null)
            .num("value", argb as f64)
            .num("knownColor", 0)
            .num("state", 2),
    )
}

fn bitmap(png: Vec<u8>) -> Rc<Obj> {
    Rc::new(Obj::new(&cls::BITMAP).set("Data", V::Bytes(png)))
}

fn str_list() -> V {
    V::Obj(Rc::new(
        Obj::new(&cls::STR_LIST)
            .set("_items", V::Strs(Vec::new()))
            .num("_size", 0)
            .num("_version", 0),
    ))
}

/// Felder, die jedes Element hat (aus `GraphItem`).
fn base(o: Obj, kind: &str, display: String, x: f32, y: f32) -> Obj {
    o.set("AcceptDataList", str_list())
        .flag("hide", false)
        .flag("useGradient", false)
        .flag("enabled", false)
        .text("TypeName", kind)
        .set("SubTypeName", V::Null)
        .text("_DisplayName", display)
        .num("posX", x.round())
        .num("posY", y.round())
        .flag("revert", false)
        .flag("fahrenheit", false)
}

/// Messwert-Quelle in TURZX: Name, Unterteil, englischer Anzeigename, Einheitenzeichen und
/// Beispielwert, wie sie in echten Themes stehen.
struct Data {
    name: &'static str,
    sub: Option<String>,
    eng: &'static str,
    unit: &'static str,
    sample: &'static str,
}

fn data(name: &'static str, eng: &'static str, unit: &'static str, sample: &'static str) -> Data {
    Data {
        name,
        sub: None,
        eng,
        unit,
        sample,
    }
}

fn m_data(d: &Data, show_unit: bool) -> V {
    let with_unit = if show_unit {
        format!("{}{}", d.sample, d.unit)
    } else {
        d.sample.to_string()
    };
    V::Obj(Rc::new(
        Obj::new(&cls::M_DATA)
            .set("content", V::Null)
            .set(
                "DataQueue",
                V::Obj(Rc::new(
                    Obj::new(&cls::QUEUE)
                        .set("_array", V::Strs(Vec::new()))
                        .num("_head", 0)
                        .num("_tail", 0)
                        .num("_size", 0)
                        .num("_version", 0),
                )),
            )
            .num("queueLen", 0)
            .flag("ShowUnit", show_unit)
            .text("DataName", d.name)
            .text("Sanma_Eng_Name", d.eng)
            .set("SubName", d.sub.clone().map_or(V::Null, V::Str))
            .set("b_DataName", V::Null)
            .text("DisplayName", d.eng)
            .num("Rate", 0.5)
            .text("ValueWithUnit", with_unit)
            .text("_Value", d.sample)
            .flag("_IsEnabled", true),
    ))
}

/// Sensor (und Zahlenformat) → TURZX-Datenquelle. Zweiter Wert: Formatierung weicht ab.
fn sensor_data(sensor: &str, format: ValueFormat) -> Option<(Data, bool)> {
    use ValueFormat as F;
    let plain = matches!(format, F::ValueUnit | F::Value);
    let d = match sensor {
        "cpu.load" => (data("CPULOAD", "Cpu Usage", "%", "88"), plain),
        "cpu.clock" if format == F::Ghz => (data("CPUCLOCK_G", "Cpu Freq_G", "G", "4.8"), true),
        "cpu.clock" => (data("CPUCLOCK", "Cpu Freq", "M", "4800"), plain),
        "cpu.temp" => (data("CPUTEMP", "Cpu Temp", "°", "88"), plain),
        "cpu.power" => (data("CPUPWR", "Cpu Power", "W", "200"), plain),
        "cpu.fan" => (data("CPUFAN", "Cpu Fan", "R", "1888"), plain),
        "cpu.voltage" => (data("CPUVOLTAGE", "Cpu Voltage", "V", "1.2"), true),
        "gpu.load" => (data("GPULOAD", "Gpu Usage", "%", "88"), plain),
        "gpu.temp" => (data("GPUTEMP", "Gpu Temp", "°", "88"), plain),
        "gpu.clock" if format == F::Ghz => (data("GPUCLOCK_G", "Gpu Clock_G", "G", "2.1"), true),
        "gpu.clock" => (data("GPUCLOCK", "Gpu Clock", "M", "2100"), plain),
        "gpu.power" => (data("GPUPWR", "GPU POWER", "W", "200"), plain),
        "gpu.fan.rpm" => (data("GPUFAN", "Gpu Fan", "R", "1888"), plain),
        "gpu.vram.used" => (data("GPURAM", "GRam Used", "M", "4096"), format == F::Mb),
        "gpu.vram.load" => (data("GPURAMLOAD", "GRam Usage", "%", "88"), plain),
        "gpu.voltage" => (data("GPUVOLTAGE", "Gpu Voltage", "V", "1.0"), true),
        "mem.load" => (data("RAMLOAD", "Ram Usage", "%", "88"), plain),
        "mem.used" if format == F::Gb => (data("RAM_GB", "Ram Used(GB)", "G", "8.8"), true),
        "mem.used" => (data("RAM", "Ram Used", "M", "8888"), format == F::Mb),
        "mem.free" => (data("RAMVALID", "Valid Ram", "M", "8888"), format == F::Mb),
        "net.up" => (
            data("UPSPEED", "UpLoadSpeed", "KB/s", "888"),
            format == F::KbS,
        ),
        "net.down" => (
            data("DOWNDSPEED", "DownLoadSpeed", "KB/s", "888"),
            format == F::KbS,
        ),
        "audio.volume" => (data("Volume", "Volume", "%", "88"), plain),
        "game.fps" => (data("FPS", "FPS", "", "60"), plain),
        s => {
            if let Some(d) = s
                .strip_prefix("disk.")
                .and_then(|r| r.strip_suffix(".load"))
                .filter(|d| d.len() == 1)
            {
                let mut x = data("DRVLOAD", "DriveUsage", "%", "88");
                x.sub = Some(d.to_string());
                (x, plain)
            } else {
                let n = s
                    .strip_prefix("drive.")
                    .and_then(|r| r.strip_suffix(".temp"))
                    .filter(|n| n.parse::<u8>().is_ok())?;
                let mut x = data("HDDTEMP", "HDDTemp", "°", "38");
                x.sub = Some(n.to_string());
                (x, plain)
            }
        }
    };
    Some(d)
}

/// Uhr → TURZX-Datenquelle. Zweiter Wert: genau so wie bei uns.
fn clock_data(f: ClockFormat) -> (Data, bool) {
    let mk = |name, sub: &str, eng, sample| Data {
        name,
        sub: Some(sub.to_string()),
        eng,
        unit: "",
        sample,
    };
    match f {
        ClockFormat::Time => (mk("TIME", "h:m", "Time", "12:00"), true),
        ClockFormat::TimeSeconds => (mk("TIME", "h:m:s", "Time", "12:00:00"), true),
        ClockFormat::DateIso => (mk("DATE", "Y-M-D", "Date", "2026-01-01"), true),
        ClockFormat::Year => (mk("DATE", "Y", "Date", "2026"), true),
        ClockFormat::Month => (mk("DATE", "M", "Date", "01"), true),
        ClockFormat::WeekdayShortEn => (mk("DAY", "Day_en", "Day", "Mon"), true),
        ClockFormat::Weekday | ClockFormat::WeekdayShort => {
            (mk("DAY", "Day_en", "Day", "Mon"), false)
        }
        ClockFormat::Hour12 => (mk("TIME", "h_12", "Time", "12"), true),
        ClockFormat::Minute => (mk("TIME", "m", "Time", "00"), true),
        ClockFormat::Second => (mk("TIME", "s", "Time", "00"), true),
        ClockFormat::Hour => (mk("TIME", "h:m", "Time", "12:00"), false),
        _ => (mk("DATE", "Y-M-D", "Date", "2026-01-01"), false),
    }
}

fn parse_hex(s: &str) -> [u8; 4] {
    let h = s.trim().trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
    match h.len() {
        6 => [b(0), b(2), b(4), 255],
        8 => [b(0), b(2), b(4), b(6)],
        _ => [255, 255, 255, 255],
    }
}

// ------------------------------------------------------------------------------- Export

/// Leinwandgrößen, die es in echten TURZX-Themes gibt: (Breite, Höhe, `isLanscape`, Ordner).
const SIZES: [(u32, u32, bool, &str); 3] = [
    (1920, 480, false, "4801920"),
    (480, 1920, true, "4801920"),
    (960, 320, false, "320960"),
];

/// Bewegt sich (Messwert, Uhr) – wird ein TURZX-Element statt Teil eines Bildes.
fn is_live(l: &Layer) -> bool {
    match l {
        Layer::Sensor { .. }
        | Layer::Clock { .. }
        | Layer::Bar { .. }
        | Layer::Ring { .. }
        | Layer::Graph { .. } => true,
        Layer::Text { text, .. } => model_token(text).is_some(),
        _ => false,
    }
}

/// Text, der nur aus einem Namen dieses PCs besteht, den TURZX auch kennt.
fn model_token(text: &str) -> Option<Data> {
    let d = |name, eng| Data {
        name,
        sub: None,
        eng,
        unit: "",
        sample: "",
    };
    match text.trim() {
        "{cpu.name}" => Some(d("CPUMODEL", "CPU MODEL")),
        "{gpu.name}" => Some(d("GPUMODEL", "GPU MODEL")),
        "{mem.name}" => Some(d("RAMMODEL", "RAM MODEL")),
        _ => None,
    }
}

/// Ebenen als Bild rendern (durchsichtig außer beim untersten), auf den sichtbaren Teil
/// zugeschnitten. `None`: nichts zu sehen.
fn render_group(
    pkg: &Package,
    layers: Vec<LayerEntry>,
    bottom: bool,
) -> Option<(Vec<u8>, u32, u32)> {
    let mut p = pkg.clone();
    p.theme.layers = layers;
    p.theme.properties.clear();
    if !bottom {
        p.theme.canvas.background = "#00000000".into();
    }
    let img =
        de_theme::Renderer::new(p, true).render(&crate::sample_values(), &de_theme::clock::now());
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, px) in img.enumerate_pixels() {
        if px[3] > 0 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x1 < x0 {
        return None;
    }
    let cut = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(cut)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some((png, x0, y0))
}

fn element_name(i: usize, l: &Layer) -> String {
    let kind = match l {
        Layer::Rect { .. } => "Fläche",
        Layer::Image { .. } => "Bild",
        Layer::Video { .. } => "Video",
        Layer::Text { .. } => "Text",
        Layer::Sensor { sensor, .. } => return format!("#{} Messwert {sensor}", i + 1),
        Layer::Bar { sensor, .. } => return format!("#{} Balken {sensor}", i + 1),
        Layer::Ring { sensor, .. } => return format!("#{} Ring {sensor}", i + 1),
        Layer::Graph { sensor, .. } => return format!("#{} Verlauf {sensor}", i + 1),
        Layer::Clock { .. } => "Uhr",
        Layer::Cover { .. } => "Cover",
        Layer::Visualizer { .. } => "Visualizer",
        Layer::Particles { .. } => "Effect",
        Layer::Model { .. } => "3D",
    };
    format!("#{} {kind}", i + 1)
}

/// Schrift eines Text-Elements. Gibt (FontConfig, Pixelgröße) und sammelt Abweichungen.
fn font(st: &TextStyle, h: f32, why: &mut Vec<(&'static str, &'static str)>) -> (V, f32) {
    let px = st.size * h;
    let family = if st.font.starts_with("assets/") {
        why.push((
            "Schrift aus dem Theme: TURZX nimmt nur installierte Schriften (Arial)",
            "font from the theme: TURZX only uses installed fonts (Arial)",
        ));
        "Arial".to_string()
    } else {
        st.font.clone()
    };
    let (idx, label) = match st.align {
        Align::Left => (0, "Left"),
        Align::Center => (1, "Center"),
        Align::Right => (2, "Right"),
    };
    let f = Obj::new(&cls::FONT)
        .flag("isBold", st.bold)
        .text("name", family)
        .num("size", (px * 72.0 / 96.0).round())
        .num("interval", 0.0)
        .set("color", color(parse_hex(&st.color)))
        .set(
            "GrColor",
            if st.gradient.is_empty() {
                V::Inline(color_empty())
            } else {
                color(parse_hex(&st.gradient))
            },
        )
        .num(
            "GrDirection",
            if st.gradient.is_empty() {
                0
            } else {
                st.gradient_dir.min(3) as i32 + 1
            },
        )
        .set(
            "alignment",
            V::Obj(Rc::new(
                Obj::new(&cls::ALIGN)
                    .text("displayName", label)
                    .num("index", idx),
            )),
        );
    (V::Obj(Rc::new(f)), px)
}

/// Lage eines Textes: TURZX setzt den Text oben am Punkt, links/mittig/rechts je Ausrichtung.
fn text_pos(rect: &de_theme::model::Rect, st: &TextStyle, px: f32, w: f32, h: f32) -> (f32, f32) {
    let x = match st.align {
        Align::Left => rect.x * w,
        Align::Center => (rect.x + rect.w / 2.0) * w,
        Align::Right => (rect.x + rect.w) * w,
    };
    let y = if st.gdi {
        rect.y * h
    } else {
        (rect.y + rect.h / 2.0) * h - px * 1.25 / 2.0
    };
    (x, y.max(0.0))
}

/// Theme als `.turtheme` nach `out` schreiben.
pub fn export(pkg: &Package, out: &Path) -> Result<Report, ConvertError> {
    let (cw, ch) = (pkg.theme.canvas.width, pkg.theme.canvas.height);
    let Some(&(_, _, landscape, folder)) = SIZES.iter().find(|s| s.0 == cw && s.1 == ch) else {
        return Err(ConvertError::Canvas(cw as i64, ch as i64));
    };
    let (w, h) = (cw as f32, ch as f32);
    let mut report = Report::default();
    report.note(
        "Ungeprüft in der TURZX-App: Aufbau nach echten Themes der App 4.2.1.3. Feste Teile (Hintergrund, Bilder, Texte, Flächen) sind zu Bildern gerendert.",
        "Not tested in the TURZX app: layout follows real themes of app 4.2.1.3. Static parts (background, images, text, shapes) are rendered to images.",
    );
    report.note(
        &format!("In der TURZX-App über „Theme importieren“ öffnen oder in den Ordner theme\\{folder} der App legen."),
        &format!("Open it in the TURZX app via \"import theme\" or put it into the app's theme\\{folder} folder."),
    );

    let mut items: Vec<Rc<Obj>> = Vec::new();
    let mut group: Vec<LayerEntry> = Vec::new();
    let mut group_names: Vec<String> = Vec::new();
    let mut images = 0;
    let flush = |group: &mut Vec<LayerEntry>,
                 names: &mut Vec<String>,
                 items: &mut Vec<Rc<Obj>>,
                 images: &mut usize,
                 report: &mut Report| {
        // Das unterste Bild trägt auch die Hintergrundfarbe der Leinwand.
        let bottom = *images == 0 && items.is_empty();
        if group.is_empty() && !bottom {
            return;
        }
        if let Some((png, x, y)) = render_group(pkg, std::mem::take(group), bottom) {
            let file = format!("ebene{}.png", *images + 1);
            let bmp = bitmap(png);
            let o = Obj::new(&cls::IMAGE)
                .num("step", 0.02)
                .num("zoom_rate", 1.0)
                .set("bitmap", V::Obj(bmp.clone()))
                .set("O_bitmap", V::Obj(bmp))
                .text("ImgName", file.clone());
            let o = base(o, "Image", format!("Image_{file}"), x as f32, y as f32)
                .set("m_data", V::Null)
                .set("fontConfig", V::Null);
            items.push(Rc::new(o));
        }
        *images += 1;
        for n in names.drain(..) {
            report.push(
                n,
                Status::Taken,
                "als Teil eines Bildes",
                "as part of an image",
            );
        }
    };

    for (i, e) in pkg.theme.layers.iter().enumerate() {
        let l = &e.layer;
        let name = element_name(i, l);
        // Sonst stünde das Lied, das gerade läuft, fest im exportierten Bild.
        if l.is_media() {
            report.lost(
                name,
                "Musik-Anzeige gibt es in TURZX nicht",
                "TURZX has no music display",
            );
            continue;
        }
        if !is_live(l) {
            if let Layer::Video { .. } = l {
                report.approx(
                    name.clone(),
                    "als Standbild; Videos setzt du in der TURZX-App selbst ein",
                    "as a still; add videos in the TURZX app yourself",
                );
                group.push(e.clone());
                continue;
            }
            group.push(e.clone());
            group_names.push(name);
            continue;
        }
        flush(
            &mut group,
            &mut group_names,
            &mut items,
            &mut images,
            &mut report,
        );
        let mut why: Vec<(&'static str, &'static str)> = Vec::new();
        // Abschnitte, Füllrichtung und Verlaufsstil werden unten je Art übertragen.
        let effects = de_theme::model::Fx {
            segments: 0,
            reverse: false,
            square: false,
            fill: String::new(),
            border: String::new(),
            border_width: 0.0,
            line_width: 0.0,
            ..e.fx.clone()
        };
        if !effects.is_default() {
            why.push((
                "Effekte (Schatten, Leuchten, Deckkraft) gibt es dort nicht",
                "effects (shadow, glow, opacity) do not exist there",
            ));
        }
        let item = match l {
            Layer::Sensor {
                rect,
                sensor,
                format,
                prefix,
                suffix,
                style,
            } => {
                let Some((d, exact)) = sensor_data(sensor, *format) else {
                    report.lost(
                        name,
                        "diesen Messwert hat TURZX nicht",
                        "TURZX has no such reading",
                    );
                    continue;
                };
                if !exact {
                    why.push(("Zahlenformat wie in TURZX", "number format as in TURZX"));
                }
                if !prefix.is_empty() {
                    why.push((
                        "Text vor dem Wert fehlt",
                        "text before the value is missing",
                    ));
                }
                let show_unit = !suffix.trim().is_empty();
                if show_unit && suffix.trim() != d.unit {
                    why.push(("Einheit wie in TURZX", "unit as in TURZX"));
                }
                let (f, px) = font(style, h, &mut why);
                let (x, y) = text_pos(rect, style, px, w, h);
                base(
                    Obj::new(&cls::ITEM),
                    "Data",
                    format!("Data--{}", d.eng),
                    x,
                    y,
                )
                .set("m_data", m_data(&d, show_unit))
                .set("fontConfig", f)
            }
            Layer::Clock {
                rect,
                format,
                style,
            } => {
                let (d, exact) = clock_data(*format);
                if !exact {
                    why.push((
                        "anderes Uhrzeit- oder Datumsformat",
                        "different time or date format",
                    ));
                }
                let (f, px) = font(style, h, &mut why);
                let (x, y) = text_pos(rect, style, px, w, h);
                base(
                    Obj::new(&cls::ITEM),
                    "Data",
                    format!("Data--{}", d.eng),
                    x,
                    y,
                )
                .set("m_data", m_data(&d, false))
                .set("fontConfig", f)
            }
            Layer::Text { rect, text, style } => {
                let d = model_token(text).expect("is_live");
                let (f, px) = font(style, h, &mut why);
                let (x, y) = text_pos(rect, style, px, w, h);
                why.push((
                    "Name so geschrieben, wie TURZX ihn liest",
                    "name written the way TURZX reads it",
                ));
                base(
                    Obj::new(&cls::ITEM),
                    "Data",
                    format!("Data--{}", d.eng),
                    x,
                    y,
                )
                .set("m_data", m_data(&d, false))
                .set("fontConfig", f)
            }
            Layer::Bar {
                rect,
                sensor,
                min,
                max,
                color: fg,
                background,
                radius,
                vertical,
            } => {
                let Some((d, _)) = sensor_data(sensor, ValueFormat::Value) else {
                    report.lost(
                        name,
                        "diesen Messwert hat TURZX nicht",
                        "TURZX has no such reading",
                    );
                    continue;
                };
                if !(*min == 0.0
                    && *max == 100.0
                    && de_sensors::unit_of(sensor) == Some(de_sensors::Unit::Percent))
                {
                    why.push(("Skala wie in TURZX", "scale as in TURZX"));
                }
                let (fg, bg) = (parse_hex(fg), parse_hex(background));
                let clear = bg[3] == 0;
                let (bw, bh) = (rect.w * w, rect.h * h);
                let (len, thick) = if *vertical { (bh, bw) } else { (bw, bh) };
                if e.fx.segments > 0 {
                    why.push((
                        "Abschnitte als durchgehender Balken",
                        "segments shown as a solid bar",
                    ));
                }
                // 0 = von links, 3 = von unten (am Vorschaubild geprüft); 1 und 2 umgekehrt.
                let direction = match (*vertical, e.fx.reverse) {
                    (false, false) => 0,
                    (false, true) => 1,
                    (true, true) => 2,
                    (true, false) => 3,
                };
                let o = Obj::new(&cls::STATUBAR)
                    .num("direction", direction)
                    .flag("trBack", clear)
                    .flag("fillBack", !clear)
                    .num("lineWidth", 0)
                    .num("width", len.round())
                    .num("height", thick.round())
                    .num("radius", (radius * h).round())
                    .set("FrontColor", color(fg))
                    .num("FrontAlpha", fg[3])
                    .set("BackColor", color(bg))
                    .num("BackAlpha", bg[3])
                    .set("GradientColor", V::Inline(color_empty()))
                    .flag("useSubsection", false)
                    .num("SplitBlockWidth", 0)
                    .num("SplitBlankWidth", 0);
                base(
                    o,
                    "StatuBar",
                    format!("StatuBar--{}", d.eng),
                    rect.x * w,
                    rect.y * h,
                )
                .set("m_data", m_data(&d, false))
                .set("fontConfig", V::Null)
            }
            Layer::Ring {
                rect,
                sensor,
                min,
                max,
                color: fg,
                background,
                thickness,
                start,
                sweep,
            } => {
                let Some((d, _)) = sensor_data(sensor, ValueFormat::Value) else {
                    report.lost(
                        name,
                        "diesen Messwert hat TURZX nicht",
                        "TURZX has no such reading",
                    );
                    continue;
                };
                if !(*min == 0.0
                    && *max == 100.0
                    && de_sensors::unit_of(sensor) == Some(de_sensors::Unit::Percent))
                {
                    why.push(("Skala wie in TURZX", "scale as in TURZX"));
                }
                if (*sweep - 360.0).abs() > 0.5 {
                    why.push((
                        "Bogen: Start und Umfang ungeprüft (echte Themes haben nur volle Kreise)",
                        "arc: start and length untested (real themes only have full circles)",
                    ));
                }
                let aw = (thickness * h).round().max(1.0);
                let side = (rect.w * w).min(rect.h * h);
                let cx = (rect.x + rect.w / 2.0) * w;
                let cy = (rect.y + rect.h / 2.0) * h;
                let d_ = (side - aw).max(2.0);
                let (fg, bg) = (parse_hex(fg), parse_hex(background));
                let start = start.rem_euclid(360.0);
                if e.fx.segments > 0 {
                    why.push((
                        "Blöcke als durchgehender Bogen",
                        "blocks shown as a solid arc",
                    ));
                }
                let o = Obj::new(&cls::ARCHBAR)
                    .flag("useBlock", false)
                    .flag("revert", false)
                    .flag("round", false)
                    .flag("trBack", bg[3] == 0)
                    .flag("fillBack", false)
                    .num("archWidth", aw)
                    .num("lineWidth", 0)
                    .num("diameter", d_.round())
                    .num("height", 30)
                    .num("startPer", (start / 3.6).round())
                    .num("totalAngel", sweep.clamp(1.0, 360.0).round())
                    .set("FrontColor", color(fg))
                    .num("FrontAlpha", fg[3])
                    .set("BackColor", color(bg))
                    .num("BackAlpha", bg[3])
                    .num("SplitBlockWidth", 0)
                    .num("SplitBlankWidth", 0)
                    .flag("HasRingBorder", false)
                    .set("GradientColor", V::Inline(color_empty()));
                let (x, y) = (cx - d_ / 2.0, cy - d_ / 2.0);
                base(o, "ArchBar", format!("ArchBar--{}", d.eng), x, y)
                    .set("m_data", m_data(&d, false))
                    .set("fontConfig", V::Null)
            }
            Layer::Graph { .. } => {
                report.lost(
                    name,
                    "Verläufe lassen sich nach TURZX noch nicht übertragen",
                    "graphs cannot be exported to TURZX yet",
                );
                continue;
            }
            _ => unreachable!("nur bewegte Ebenen"),
        };
        items.push(Rc::new(item));
        if why.is_empty() {
            report.taken(name);
        } else {
            let de: Vec<&str> = why.iter().map(|w| w.0).collect();
            let en: Vec<&str> = why.iter().map(|w| w.1).collect();
            report.approx(name, &de.join("; "), &en.join("; "));
        }
    }
    flush(
        &mut group,
        &mut group_names,
        &mut items,
        &mut images,
        &mut report,
    );

    // Vorschaubild für die TURZX-App: ganzes Theme mit Beispielwerten.
    let full = de_theme::Renderer::new(pkg.clone(), true)
        .render(&crate::sample_values(), &de_theme::clock::now());
    let mut pic = Vec::new();
    image::DynamicImage::ImageRgba8(full)
        .write_to(&mut std::io::Cursor::new(&mut pic), image::ImageFormat::Png)
        .map_err(|e| ConvertError::Io(e.to_string()))?;

    let n = items.len();
    let list = Obj::new(&cls::ITEM_LIST)
        .set("_items", V::Items(items))
        .num("_size", n as f64)
        .num("_version", n as f64);
    let obs = Obj::new(&cls::OBS)
        .set(
            "_monitor",
            V::Obj(Rc::new(Obj::new(&cls::MONITOR).num("_busyCount", 0))),
        )
        .set("Collection`1+items", V::Obj(Rc::new(list)));
    let name = pkg.theme.meta.name.trim();
    let root = Obj::new(&cls::THEME)
        .flag("setColor", false)
        .set("frontColor", V::Inline(color_empty()))
        .set("backColor", V::Inline(color_empty()))
        .flag("isVisualTheme", false)
        .flag("isTempTheme", false)
        .flag("isAidaTheme", false)
        .flag("isAidaTransparent", false)
        .set("aidaLoadMark", V::Null)
        .flag("reload", false)
        .text("name", if name.is_empty() { "Theme" } else { name })
        .flag("isLanscape", landscape)
        .num("width", cw)
        .num("height", ch)
        .text("themePath", out.display().to_string())
        .set("themePic", V::Obj(bitmap(pic)))
        .set("videoPath", V::Null)
        .set("o_videoPath", V::Null)
        .set("videoTargetPath", V::Null)
        .set("videoName", V::Null)
        .num("FrameRate", 0)
        .set("GraphList", V::Obj(Rc::new(obs)));
    let bytes = Writer::new().finish(root);
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| ConvertError::Io(e.to_string()))?;
    }
    std::fs::write(out, bytes).map_err(|e| ConvertError::Io(e.to_string()))?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names() {
        assert_eq!(short("GraphItem+<posX>k__BackingField"), "posX");
        assert_eq!(short("<name>k__BackingField"), "name");
        assert_eq!(short("GraphItem+_DisplayName"), "_DisplayName");
        assert_eq!(short("Collection`1+items"), "Collection`1+items");
    }

    #[test]
    fn every_set_field_exists() {
        // Baut alle Objektarten einmal; `set` prüft im Debug-Bau jeden Feldnamen.
        let d = data("CPULOAD", "Cpu Usage", "%", "88");
        let _ = m_data(&d, true);
        let _ = str_list();
        let mut why = Vec::new();
        let _ = font(
            &TextStyle {
                font: "Arial".into(),
                bold: false,
                size: 0.1,
                color: "#ffffff".into(),
                align: Align::Left,
                gdi: false,
                gradient: String::new(),
                gradient_dir: 0,
            },
            480.0,
            &mut why,
        );
    }
}
