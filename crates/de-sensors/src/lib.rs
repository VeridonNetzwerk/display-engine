// SPDX-License-Identifier: GPL-3.0-or-later
//! Sensorwerte, die Display Engine selbst ausliest – ohne Dienst und ohne Zusatzprogramm.
//!
//! Quellen (alle von Windows bzw. vom Grafiktreiber, nichts wird mitgeliefert):
//! - Leistungsindikatoren (PDH), wie sie der Task-Manager nutzt: CPU-Last und -Takt, Netz, GPU-Last.
//! - `GlobalMemoryStatusEx`, `GetTickCount64`, `GetDiskFreeSpaceExW`: RAM, Laufzeit, Laufwerke.
//! - DXGI und D3DKMT, wie der Task-Manager: Haupt-GPU, VRAM, GPU-Temperatur, -Takt und
//!   Lüfterdrehzahl für alle Hersteller.
//! - NVML (`nvml.dll`, kommt mit dem NVIDIA-Treiber): nur für Lüfter in % und Leistung in Watt,
//!   weil die Bibliothek rund 20 MB Speicher kostet.
//!
//! Gelesen wird nur, was angefragt wird. Werte, die es auf einem PC nicht gibt, fehlen einfach.
//! - Core Audio: Lautstärke. `StorageDeviceTemperatureProperty`: Temperatur der Laufwerke.
//!
//! - PawnIO-Treiber (wenn installiert und mit Adminrechten): CPU-Temperatur, -Leistung und
//!   -Spannung, Mainboard-Lüfter (Super-I/O).
//! - NvAPI (`nvapi64.dll`, NVIDIA-Treiber): GPU-Kernspannung.

use std::collections::BTreeMap;

#[cfg(windows)]
mod extra;
#[cfg(windows)]
mod fps;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod input;
pub mod media;
#[cfg(windows)]
mod nvapi;
#[cfg(windows)]
mod nvml;
#[cfg(windows)]
mod pawnio;
#[cfg(windows)]
mod pdh;
pub mod spectrum;
#[cfg(windows)]
mod superio;
#[cfg(windows)]
mod sys;
pub mod weather;

/// Einheit eines Sensorwerts. Bestimmt die Formatierung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Percent,
    Celsius,
    Bytes,
    BytesPerSec,
    Mhz,
    Watt,
    Seconds,
    Rpm,
    /// Bilder pro Sekunde.
    Fps,
    /// Kilometer pro Stunde (Wind).
    Kmh,
    /// Ereignisse pro Minute (Eingaben).
    PerMinute,
    Volt,
}

/// Ein Sensor, den es auf diesem PC gibt.
#[derive(Debug, Clone, PartialEq)]
pub struct SensorInfo {
    /// Standardisierter Name, z. B. `cpu.load`, `gpu.temp`, `disk.C.free`.
    pub id: String,
    pub unit: Unit,
    pub label_de: String,
    pub label_en: String,
}

/// Anzahl der Lüfteranschlüsse am Mainboard (`board.fan.1` …), wie beim NCT6798D.
pub const BOARD_FANS: u32 = 7;
/// Anschluss des CPU-Lüfters (0 = „Fan #1“).
#[cfg(windows)]
const CPU_FAN_INDEX: usize = 1;

/// Feste Sensoren: (id, Einheit, Deutsch, Englisch).
const FIXED: &[(&str, Unit, &str, &str)] = &[
    ("cpu.load", Unit::Percent, "CPU-Last", "CPU load"),
    ("cpu.clock", Unit::Mhz, "CPU-Takt", "CPU clock"),
    (
        "cpu.temp",
        Unit::Celsius,
        "CPU-Temperatur",
        "CPU temperature",
    ),
    ("cpu.power", Unit::Watt, "CPU-Leistung", "CPU power"),
    ("cpu.voltage", Unit::Volt, "CPU-Spannung", "CPU voltage"),
    ("cpu.fan", Unit::Rpm, "CPU-Lüfter", "CPU fan"),
    (
        "cpu.fan.percent",
        Unit::Percent,
        "CPU-Lüfter %",
        "CPU fan %",
    ),
    ("mem.load", Unit::Percent, "RAM-Auslastung", "RAM usage"),
    ("mem.used", Unit::Bytes, "RAM belegt", "RAM used"),
    ("mem.total", Unit::Bytes, "RAM gesamt", "RAM total"),
    ("mem.free", Unit::Bytes, "RAM frei", "RAM free"),
    ("audio.volume", Unit::Percent, "Lautstärke", "Volume"),
    ("uptime", Unit::Seconds, "Laufzeit", "Uptime"),
    (
        "media.progress",
        Unit::Percent,
        "Musik: Fortschritt",
        "Music: progress",
    ),
    ("net.down", Unit::BytesPerSec, "Netz ↓", "Network ↓"),
    ("net.up", Unit::BytesPerSec, "Netz ↑", "Network ↑"),
    ("gpu.load", Unit::Percent, "GPU-Last", "GPU load"),
    ("gpu.vram.used", Unit::Bytes, "VRAM belegt", "VRAM used"),
    ("gpu.vram.total", Unit::Bytes, "VRAM gesamt", "VRAM total"),
    (
        "gpu.vram.load",
        Unit::Percent,
        "VRAM-Auslastung",
        "VRAM usage",
    ),
    (
        "gpu.temp",
        Unit::Celsius,
        "GPU-Temperatur",
        "GPU temperature",
    ),
    ("gpu.clock", Unit::Mhz, "GPU-Takt", "GPU clock"),
    ("gpu.fan", Unit::Percent, "GPU-Lüfter %", "GPU fan %"),
    (
        "gpu.fan.rpm",
        Unit::Rpm,
        "GPU-Lüfterdrehzahl",
        "GPU fan speed",
    ),
    ("gpu.power", Unit::Watt, "GPU-Leistung", "GPU power"),
    ("gpu.voltage", Unit::Volt, "GPU-Spannung", "GPU voltage"),
    ("game.fps", Unit::Fps, "Spiel-FPS", "Game FPS"),
    (
        "input.apm",
        Unit::PerMinute,
        "Eingaben pro Minute",
        "Actions per minute",
    ),
    (
        "weather.temp",
        Unit::Celsius,
        "Wetter: Temperatur",
        "Weather: temperature",
    ),
    (
        "weather.feels",
        Unit::Celsius,
        "Wetter: gefühlt",
        "Weather: feels like",
    ),
    (
        "weather.humidity",
        Unit::Percent,
        "Wetter: Luftfeuchte",
        "Weather: humidity",
    ),
    ("weather.wind", Unit::Kmh, "Wetter: Wind", "Weather: wind"),
];

/// Sensoren, die es nur mit Treiber, laufendem Spiel oder Wetterabruf gibt.
const ON_DEMAND: &[&str] = &[
    "cpu.temp",
    "cpu.power",
    "cpu.voltage",
    "cpu.fan",
    "cpu.fan.percent",
    "gpu.voltage",
    "game.fps",
    "input.apm",
    "weather.temp",
    "weather.feels",
    "weather.humidity",
    "weather.wind",
];

/// Einheit eines Sensors anhand seines Namens (auch für Kerne und Laufwerke).
/// Alle festen Sensornamen (ohne die mit Nummer oder Laufwerk, siehe [`unit_of`]).
pub fn fixed_ids() -> impl Iterator<Item = &'static str> {
    FIXED.iter().map(|f| f.0)
}

pub fn unit_of(id: &str) -> Option<Unit> {
    if let Some(f) = FIXED.iter().find(|f| f.0 == id) {
        return Some(f.1);
    }
    let parts: Vec<&str> = id.split('.').collect();
    match parts.as_slice() {
        ["cpu", "core", n, "load"] if n.parse::<u32>().is_ok() => Some(Unit::Percent),
        ["drive", n, "temp"] if n.parse::<u32>().is_ok() => Some(Unit::Celsius),
        ["board", "fan", n]
            if n.parse::<u32>()
                .is_ok_and(|n| (1..=BOARD_FANS).contains(&n)) =>
        {
            Some(Unit::Rpm)
        }
        ["disk", d, what] if is_drive(d) => match *what {
            "load" => Some(Unit::Percent),
            "free" | "used" | "total" => Some(Unit::Bytes),
            _ => None,
        },
        _ => None,
    }
}

fn is_drive(d: &str) -> bool {
    d.len() == 1 && d.chars().all(|c| c.is_ascii_uppercase())
}

fn info(id: String, de: String, en: String) -> SensorInfo {
    let unit = unit_of(&id).unwrap_or(Unit::Percent);
    SensorInfo {
        id,
        unit,
        label_de: de,
        label_en: en,
    }
}

/// Zahl hübsch ausgeben, passend zur Einheit (deutsches Komma bei `de`).
pub fn format(value: f64, unit: Unit, de: bool) -> String {
    let num = |v: f64, digits: usize| {
        let s = format!("{v:.digits$}");
        if de { s.replace('.', ",") } else { s }
    };
    match unit {
        Unit::Percent => format!("{} %", num(value, 0)),
        Unit::Celsius => format!("{} °C", num(value, 0)),
        Unit::Mhz => {
            if value >= 1000.0 {
                format!("{} GHz", num(value / 1000.0, 2))
            } else {
                format!("{} MHz", num(value, 0))
            }
        }
        Unit::Watt => format!("{} W", num(value, 0)),
        Unit::Rpm => format!("{} {}", num(value, 0), if de { "U/min" } else { "RPM" }),
        Unit::Fps => format!("{} FPS", num(value, 0)),
        Unit::Kmh => format!("{} km/h", num(value, 0)),
        Unit::PerMinute => format!("{} APM", num(value, 0)),
        Unit::Volt => format!("{} V", num(value, 3)),
        Unit::Bytes | Unit::BytesPerSec => {
            let units = ["B", "KB", "MB", "GB", "TB"];
            let mut v = value.max(0.0);
            let mut i = 0;
            while v >= 1024.0 && i < units.len() - 1 {
                v /= 1024.0;
                i += 1;
            }
            let digits = if i == 0 || v >= 100.0 { 0 } else { 1 };
            let suffix = if unit == Unit::BytesPerSec { "/s" } else { "" };
            format!("{} {}{}", num(v, digits), units[i], suffix)
        }
        Unit::Seconds => {
            let s = value.max(0.0) as u64;
            let (d, h, m) = (s / 86_400, s / 3600 % 24, s / 60 % 60);
            if d > 0 {
                format!("{d} d {h} h")
            } else {
                format!("{h} h {m:02} min")
            }
        }
    }
}

/// Physische Laufwerke, deren Temperatur gesucht wird (`drive.0.temp` …).
const MAX_DRIVES: u32 = 8;

/// Ist das Mikrofon stumm? Höchstens alle 300 ms neu gefragt.
pub fn mic_muted() -> Option<bool> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<(Instant, Option<bool>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_millis(300)
    {
        return v;
    }
    #[cfg(windows)]
    let v = extra::mic_muted();
    #[cfg(not(windows))]
    let v = None;
    *last = Some((Instant::now(), v));
    v
}

/// Texte über diesen PC für Themes: `cpu.name`, `gpu.name`, `mem.name`. Kurz geschrieben wie
/// auf solchen Displays üblich („Ryzen 7 5700X3D“, „RTX 3080 Ti“, „32G“). Einmal gelesen.
pub fn system_text(key: &str) -> Option<String> {
    use std::sync::OnceLock;
    static NAMES: OnceLock<[Option<String>; 3]> = OnceLock::new();
    let n = NAMES.get_or_init(|| {
        #[cfg(windows)]
        {
            let ram = sys::memory().map(|(_, total)| {
                format!("{}G", (total as f64 / (1u64 << 30) as f64).round() as u64)
            });
            [
                extra::cpu_name().map(|s| short_name(&s)),
                gpu::main_name().map(|s| short_name(&s)),
                ram,
            ]
        }
        #[cfg(not(windows))]
        {
            [None, None, None]
        }
    });
    match key {
        "cpu.name" => n[0].clone(),
        "gpu.name" => n[1].clone(),
        "mem.name" => n[2].clone(),
        _ => None,
    }
}

/// Herstellernamen und Zusätze weglassen: „AMD Ryzen 7 5700X3D 8-Core Processor“ →
/// „Ryzen 7 5700X3D“, „NVIDIA GeForce RTX 3080 Ti“ → „RTX 3080 Ti“.
pub fn short_name(s: &str) -> String {
    let mut s = s.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    for cut in [" with Radeon Graphics", " CPU @", " Processor"] {
        if let Some(i) = s.find(cut) {
            s.truncate(i);
        }
    }
    let words: Vec<&str> = s
        .split_whitespace()
        .filter(|w| {
            !matches!(
                *w,
                "AMD" | "Intel" | "NVIDIA" | "GeForce" | "Core" | "Graphics"
            )
        })
        .filter(|w| !(w.ends_with("-Core") || w.ends_with("-core")))
        .collect();
    words.join(" ")
}

/// Gelesene Werte, nach Name sortiert.
pub type Readings = BTreeMap<String, f64>;

/// Liest Sensoren. Quellen werden erst geöffnet, wenn ein Wert von ihnen gebraucht wird.
pub struct Hub {
    #[cfg(windows)]
    pdh: pdh::Pdh,
    #[cfg(windows)]
    nvml: Option<Option<nvml::Nvml>>,
    #[cfg(windows)]
    gpu: Option<Option<gpu::MainGpu>>,
    /// PawnIO, sobald er sich öffnen lässt. Ohne Treiber wird es höchstens jede Minute neu
    /// versucht, damit eine Installation im laufenden Betrieb ohne Neustart wirkt.
    #[cfg(windows)]
    cpu: Option<pawnio::Cpu>,
    #[cfg(windows)]
    cpu_tried: Option<std::time::Instant>,
    /// ETW-Sitzung für `game.fps` und wann sie zuletzt gebraucht bzw. versucht wurde.
    #[cfg(windows)]
    fps: Option<fps::Fps>,
    #[cfg(windows)]
    fps_used: Option<std::time::Instant>,
    /// Zählung für `input.apm` und wann sie zuletzt gebraucht wurde.
    #[cfg(windows)]
    apm: Option<input::Apm>,
    #[cfg(windows)]
    apm_used: Option<std::time::Instant>,
    /// Super-I/O des Mainboards (über PawnIO), Versuch wie bei `cpu`.
    #[cfg(windows)]
    board: Option<superio::Board>,
    #[cfg(windows)]
    board_tried: Option<std::time::Instant>,
    #[cfg(windows)]
    nvapi: Option<Option<nvapi::NvApi>>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            pdh: pdh::Pdh::default(),
            #[cfg(windows)]
            nvml: None,
            #[cfg(windows)]
            gpu: None,
            #[cfg(windows)]
            cpu: None,
            #[cfg(windows)]
            cpu_tried: None,
            #[cfg(windows)]
            fps: None,
            #[cfg(windows)]
            fps_used: None,
            #[cfg(windows)]
            apm: None,
            #[cfg(windows)]
            apm_used: None,
            #[cfg(windows)]
            board: None,
            #[cfg(windows)]
            board_tried: None,
            #[cfg(windows)]
            nvapi: None,
        }
    }

    #[cfg(windows)]
    fn nvml(&mut self) -> Option<&nvml::Nvml> {
        self.nvml.get_or_insert_with(nvml::Nvml::load).as_ref()
    }

    /// Alle Sensoren, die es auf diesem PC gibt. Öffnet dafür alle Quellen einmal.
    pub fn list(&mut self) -> Vec<SensorInfo> {
        let mut ids: Vec<String> = FIXED.iter().map(|f| f.0.to_string()).collect();
        ids.extend((0..self.core_count()).map(|n| format!("cpu.core.{n}.load")));
        ids.extend((0..MAX_DRIVES).map(|n| format!("drive.{n}.temp")));
        ids.extend((1..=BOARD_FANS).map(|n| format!("board.fan.{n}")));
        #[cfg(windows)]
        for d in sys::drives() {
            for w in ["load", "used", "free", "total"] {
                ids.push(format!("disk.{d}.{w}"));
            }
        }
        // Werte, die erst bei Bedarf kommen (Treiber, Spiel, Internet), immer anbieten und
        // nicht zur Probe lesen: das würde eine ETW-Sitzung oder einen Wetterabruf auslösen.
        let (later, ids): (Vec<String>, Vec<String>) = ids
            .into_iter()
            .partition(|id| ON_DEMAND.contains(&id.as_str()) || id.starts_with("board.fan."));
        // Zwei Messungen, damit auch Raten (Last, Netz) einen Wert haben.
        let _ = self.read(&ids);
        std::thread::sleep(std::time::Duration::from_millis(250));
        let have = self.read(&ids);
        ids.into_iter()
            .filter(|id| have.contains_key(id))
            .chain(later)
            .map(|id| {
                let (de, en) = labels(&id);
                info(id, de, en)
            })
            .collect()
    }

    fn core_count(&self) -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    }

    /// Liest die angefragten Sensoren. Unbekannte oder nicht vorhandene fehlen im Ergebnis.
    /// Raten (Last, Netz) brauchen zwei Aufrufe; beim ersten fehlen sie.
    pub fn read<S: AsRef<str>>(&mut self, ids: &[S]) -> Readings {
        let mut out = Readings::new();
        if ids.iter().any(|i| i.as_ref().starts_with("weather.")) {
            weather::values(&mut out);
        }
        #[cfg(windows)]
        self.read_windows(ids, &mut out);
        #[cfg(not(windows))]
        let _ = ids;
        out
    }

    #[cfg(windows)]
    fn read_windows<S: AsRef<str>>(&mut self, ids: &[S], out: &mut Readings) {
        let want = |p: &str| ids.iter().any(|i| i.as_ref().starts_with(p));
        if want("mem.")
            && let Some((used, total)) = sys::memory()
        {
            out.insert("mem.used".into(), used as f64);
            out.insert("mem.total".into(), total as f64);
            out.insert("mem.free".into(), total.saturating_sub(used) as f64);
            out.insert("mem.load".into(), used as f64 * 100.0 / total.max(1) as f64);
        }
        if want("audio.volume")
            && let Some(v) = extra::volume()
        {
            out.insert("audio.volume".into(), v);
        }
        if want("drive.") {
            for n in 0..MAX_DRIVES {
                let id = format!("drive.{n}.temp");
                if ids.iter().any(|i| i.as_ref() == id)
                    && let Some(t) = extra::drive_temp(n)
                {
                    out.insert(id, t);
                }
            }
        }
        if want("uptime") {
            out.insert("uptime".into(), sys::uptime_secs() as f64);
        }
        if want("disk.") {
            for d in sys::drives() {
                if !want(&format!("disk.{d}.")) {
                    continue;
                }
                if let Some((free, total)) = sys::disk(d) {
                    let used = total.saturating_sub(free);
                    out.insert(format!("disk.{d}.free"), free as f64);
                    out.insert(format!("disk.{d}.total"), total as f64);
                    out.insert(format!("disk.{d}.used"), used as f64);
                    out.insert(
                        format!("disk.{d}.load"),
                        used as f64 * 100.0 / total.max(1) as f64,
                    );
                }
            }
        }
        let has = |id: &str| ids.iter().any(|i| i.as_ref() == id);
        if has("cpu.temp") || has("cpu.power") || has("cpu.voltage") {
            let retry = self
                .cpu_tried
                .is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(60));
            if self.cpu.is_none() && retry {
                self.cpu_tried = Some(std::time::Instant::now());
                self.cpu = pawnio::Cpu::open().ok();
            }
            if let Some(c) = &mut self.cpu {
                if has("cpu.temp")
                    && let Some(t) = c.temp()
                {
                    out.insert("cpu.temp".into(), t);
                }
                if has("cpu.power")
                    && let Some(w) = c.power()
                {
                    out.insert("cpu.power".into(), w);
                }
                if has("cpu.voltage")
                    && let Some(v) = c.voltage()
                {
                    out.insert("cpu.voltage".into(), v);
                }
            }
        }
        if want("cpu.fan") || want("board.fan.") {
            let retry = self
                .board_tried
                .is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(60));
            if self.board.is_none() && retry {
                self.board_tried = Some(std::time::Instant::now());
                self.board = superio::Board::open();
            }
            if let Some(b) = &self.board {
                for (i, rpm) in b.fans().into_iter().enumerate() {
                    let Some(rpm) = rpm else { continue };
                    out.insert(format!("board.fan.{}", i + 1), rpm);
                    // ASUS legt den CPU-Lüfter auf „Fan #2“ (wie in LibreHardwareMonitor bei
                    // ASUS-Boards mit Nuvoton-Chip). Für jedes Board einzeln ist das ungeprüft.
                    if i == CPU_FAN_INDEX {
                        out.insert("cpu.fan".into(), rpm);
                    }
                }
                if has("cpu.fan.percent")
                    && let Some(Some(p)) = b.controls().get(CPU_FAN_INDEX)
                {
                    out.insert("cpu.fan.percent".into(), *p);
                }
            }
        }
        if has("gpu.voltage")
            && let Some(v) = self
                .nvapi
                .get_or_insert_with(nvapi::NvApi::load)
                .as_ref()
                .and_then(|n| n.core_voltage())
        {
            out.insert("gpu.voltage".into(), v);
        }
        if has("media.progress")
            && let Some(v) = media::current().progress(std::time::Instant::now())
        {
            out.insert("media.progress".into(), v);
        }
        self.game_fps(has("game.fps"), out);
        self.input_apm(has("input.apm"), out);
        let mut gpu_tag = None;
        if want("gpu.") {
            let main = self.gpu.get_or_insert_with(gpu::MainGpu::find).as_ref();
            if let Some(g) = main {
                gpu_tag = Some(g.pdh_tag());
                if g.vram_total > 0 {
                    out.insert("gpu.vram.total".into(), g.vram_total as f64);
                }
                if has("gpu.temp") || has("gpu.clock") || has("gpu.fan.rpm") {
                    let p = g.perf();
                    for (k, v) in [
                        ("gpu.temp", p.temp),
                        ("gpu.clock", p.clock),
                        ("gpu.fan.rpm", p.fan_rpm),
                    ] {
                        if let Some(v) = v {
                            out.insert(k.into(), v);
                        }
                    }
                }
            }
            // NVML nur, wenn Werte gefragt sind, die Windows nicht liefert.
            let missing = |k: &str| has(k) && !out.contains_key(k);
            if (missing("gpu.fan")
                || missing("gpu.power")
                || missing("gpu.temp")
                || missing("gpu.clock"))
                && let Some(n) = self.nvml()
            {
                let g = n.read(0);
                for (k, v) in [
                    ("gpu.temp", g.temp),
                    ("gpu.clock", g.clock),
                    ("gpu.fan", g.fan),
                    ("gpu.power", g.power),
                ] {
                    if let Some(v) = v {
                        out.entry(k.into()).or_insert(v);
                    }
                }
            }
        }
        let groups = pdh::Groups {
            cpu: want("cpu.load") || want("cpu.core."),
            clock: want("cpu.clock"),
            net: want("net."),
            gpu: has("gpu.load") || has("gpu.vram.used") || has("gpu.vram.load"),
        };
        self.pdh.collect(groups, gpu_tag.as_deref(), out);
        if has("gpu.vram.load")
            && let (Some(used), Some(total)) = (out.get("gpu.vram.used"), out.get("gpu.vram.total"))
            && *total > 0.0
        {
            let load = (used * 100.0 / total).clamp(0.0, 100.0);
            out.insert("gpu.vram.load".into(), load);
        }
    }
}

#[cfg(windows)]
impl Hub {
    /// Eingaben pro Minute. Die Zählung startet beim ersten Bedarf und endet, wenn 30 s lang
    /// kein Theme den Wert braucht.
    fn input_apm(&mut self, wanted: bool, out: &mut Readings) {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        if !wanted {
            if self
                .apm_used
                .is_some_and(|t| now - t > Duration::from_secs(30))
            {
                self.apm = None;
                self.apm_used = None;
            }
            return;
        }
        if self.apm.is_none()
            && self
                .apm_used
                .is_none_or(|t| now - t > Duration::from_secs(60))
        {
            self.apm = input::Apm::start();
        }
        self.apm_used = Some(now);
        if let Some(v) = self.apm.as_mut().and_then(|a| a.read()) {
            out.insert("input.apm".into(), v);
        }
    }

    /// Spiel-FPS. Die Sitzung startet beim ersten Bedarf und endet, wenn 30 s lang kein Theme
    /// den Wert braucht. Scheitert der Start (keine Rechte), wird es erst nach 60 s neu versucht.
    fn game_fps(&mut self, wanted: bool, out: &mut Readings) {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        if !wanted {
            if self
                .fps_used
                .is_some_and(|t| now - t > Duration::from_secs(30))
            {
                self.fps = None;
            }
            return;
        }
        let retry = self
            .fps_used
            .is_none_or(|t| now - t > Duration::from_secs(60));
        if self.fps.is_none() && retry {
            self.fps = fps::Fps::start();
            self.fps_used = Some(now);
        }
        if let Some(f) = &mut self.fps {
            self.fps_used = Some(now);
            if let Some(v) = f.read() {
                out.insert("game.fps".into(), v);
            }
        }
    }
}

/// Zustand des Treibers für CPU-Temperatur und -Leistung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuDriver {
    /// PawnIO ist nicht installiert.
    Missing,
    /// PawnIO ist da, aber Display Engine läuft ohne Adminrechte.
    NeedsAdmin,
    /// PawnIO ist da, aber diese CPU wird nicht unterstützt.
    Unsupported,
    Ready,
}

/// Prüft den PawnIO-Treiber (öffnet ihn kurz).
pub fn cpu_driver() -> CpuDriver {
    #[cfg(windows)]
    {
        match pawnio::status() {
            pawnio::Status::Missing => CpuDriver::Missing,
            pawnio::Status::NeedsAdmin => CpuDriver::NeedsAdmin,
            pawnio::Status::Unsupported => CpuDriver::Unsupported,
            pawnio::Status::Ready => CpuDriver::Ready,
        }
    }
    #[cfg(not(windows))]
    CpuDriver::Unsupported
}

/// Anzeigenamen für einen Sensor.
pub fn labels(id: &str) -> (String, String) {
    if let Some(f) = FIXED.iter().find(|f| f.0 == id) {
        return (f.2.into(), f.3.into());
    }
    let parts: Vec<&str> = id.split('.').collect();
    match parts.as_slice() {
        ["cpu", "core", n, "load"] => (format!("Kern {n}"), format!("Core {n}")),
        ["drive", n, "temp"] => (
            format!("Laufwerk {n} Temperatur"),
            format!("Drive {n} temperature"),
        ),
        ["board", "fan", n] => (format!("Mainboard-Lüfter {n}"), format!("Board fan {n}")),
        ["disk", d, w] => {
            let (de, en) = match *w {
                "load" => ("belegt %", "used %"),
                "used" => ("belegt", "used"),
                "free" => ("frei", "free"),
                _ => ("gesamt", "total"),
            };
            (format!("Laufwerk {d}: {de}"), format!("Drive {d}: {en}"))
        }
        _ => (id.into(), id.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names() {
        assert_eq!(
            short_name("AMD Ryzen 7 5700X3D 8-Core Processor"),
            "Ryzen 7 5700X3D"
        );
        assert_eq!(
            short_name("AMD Ryzen 7 7735H with Radeon Graphics"),
            "Ryzen 7 7735H"
        );
        assert_eq!(
            short_name("Intel(R) Core(TM) i9-10900K CPU @ 3.70GHz"),
            "i9-10900K"
        );
        assert_eq!(short_name("NVIDIA GeForce RTX 3080 Ti"), "RTX 3080 Ti");
        assert_eq!(short_name("AMD Radeon RX 7900 XTX"), "Radeon RX 7900 XTX");
        assert_eq!(unit_of("drive.1.temp"), Some(Unit::Celsius));
        assert_eq!(unit_of("audio.volume"), Some(Unit::Percent));
    }

    #[test]
    fn units_for_fixed_and_dynamic_ids() {
        assert_eq!(unit_of("cpu.load"), Some(Unit::Percent));
        assert_eq!(unit_of("gpu.temp"), Some(Unit::Celsius));
        assert_eq!(unit_of("cpu.core.11.load"), Some(Unit::Percent));
        assert_eq!(unit_of("disk.C.free"), Some(Unit::Bytes));
        assert_eq!(unit_of("disk.c.free"), None);
        assert_eq!(unit_of("cpu.core.x.load"), None);
        assert_eq!(unit_of("gpu.vram"), None);
        assert_eq!(unit_of("gpu.fan.rpm"), Some(Unit::Rpm));
    }

    #[test]
    fn formats_values_per_unit() {
        assert_eq!(format(42.4, Unit::Percent, true), "42 %");
        assert_eq!(format(63.0, Unit::Celsius, false), "63 °C");
        assert_eq!(format(3600.0, Unit::Mhz, true), "3,60 GHz");
        assert_eq!(format(800.0, Unit::Mhz, true), "800 MHz");
        assert_eq!(format(1536.0, Unit::Bytes, false), "1.5 KB");
        assert_eq!(
            format(16.0 * 1024.0 * 1024.0 * 1024.0, Unit::Bytes, true),
            "16,0 GB"
        );
        assert_eq!(format(250.0 * 1024.0 * 1024.0, Unit::Bytes, true), "250 MB");
        assert_eq!(
            format(2.5 * 1024.0 * 1024.0, Unit::BytesPerSec, true),
            "2,5 MB/s"
        );
        assert_eq!(format(3725.0, Unit::Seconds, true), "1 h 02 min");
        assert_eq!(format(200_000.0, Unit::Seconds, true), "2 d 7 h");
        assert_eq!(format(-5.0, Unit::Bytes, true), "0 B");
        assert_eq!(format(1450.0, Unit::Rpm, true), "1450 U/min");
        assert_eq!(format(1450.0, Unit::Rpm, false), "1450 RPM");
    }

    #[test]
    fn labels_in_both_languages() {
        assert_eq!(labels("cpu.load").0, "CPU-Last");
        assert_eq!(
            labels("cpu.core.3.load"),
            ("Kern 3".into(), "Core 3".into())
        );
        assert_eq!(labels("disk.D.free").1, "Drive D: free");
    }
}
