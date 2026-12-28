// SPDX-License-Identifier: GPL-3.0-or-later
//! Engine: besitzt alle Displays, sendet Bilder, verbindet nach Ab- und Anstecken neu.
//!
//! Läuft in einem eigenen Thread. Die Oberfläche schickt `Cmd`s und bekommt `Event`s.
//! Verbunden wird erst beim ersten Senden; Geräte außerhalb des Katalogs werden nie geöffnet,
//! ungeprüfte Modelle nur nach Zustimmung.

use de_core::consent::Consent;
use de_devices::catalog::{Model, Status};
use de_devices::display::Display;
use image::RgbaImage;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub const SCAN_INTERVAL: Duration = Duration::from_secs(2);
/// Suchabstand, wenn niemand zuschaut (Fenster zu) und kein Display auf Wiederkehr wartet.
/// Spart dauerhaft Rechenzeit (eine Suche kostet einige Millisekunden).
pub const SCAN_INTERVAL_IDLE: Duration = Duration::from_secs(10);
/// Ab diesem Bildabstand braucht es den feinen Windows-Zeitgeber nicht (Sensor-Themes,
/// Diashows). Der feine Zeitgeber kostet systemweit Strom.
const FINE_TIMER_BELOW: Duration = Duration::from_millis(100);

/// Ein gefundenes Gerät (oder das virtuelle Display).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    pub key: String,
    pub model: Option<Model>,
    pub product: Option<String>,
    pub usb_id: Option<(u16, u16)>,
    pub is_virtual: bool,
}

/// Was die Oberfläche über ein Gerät weiß.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceState {
    pub info: DeviceInfo,
    pub present: bool,
    pub connected: bool,
    pub firmware: Option<String>,
    pub has_consent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailKind {
    /// Modell ungeprüft, Nutzer hat noch nicht zugestimmt.
    NeedsConsent,
    /// Gerät steht nicht im Katalog – wird nie beschrieben.
    Unsupported,
    /// Gerät ist nicht (mehr) angeschlossen.
    Missing,
    /// Öffnen nicht möglich, meist weil die Hersteller-App läuft.
    Busy,
    /// Senden fehlgeschlagen.
    Send,
    /// GIF oder Video lässt sich nicht (weiter) lesen.
    Media,
}

/// Eine laufende Animation: liefert fertige Bilder in Bildspeicher-Größe und wie lange
/// jedes stehen bleibt. Läuft im Engine-Thread.
pub trait Animation: Send {
    fn next(&mut self) -> Result<(RgbaImage, Duration), String>;

    /// Zeigt etwas, das sofort sichtbar sein muss (Equalizer): nichts im Voraus rendern oder kodieren.
    fn live(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Devices {
        devices: Vec<DeviceState>,
        vendor_apps: Vec<String>,
    },
    Shown {
        key: String,
    },
    Reconnected {
        key: String,
    },
    Failed {
        key: String,
        kind: FailKind,
        detail: String,
    },
}

pub enum Cmd {
    Show {
        key: String,
        frame: RgbaImage,
    },
    /// Spielt eine Animation ab, bis ein anderes Bild oder eine andere Animation kommt.
    Play {
        key: String,
        anim: Box<dyn Animation>,
    },
    Brightness {
        key: String,
        percent: u8,
    },
    /// Höchstens so viele Bilder pro Sekunde an jedes Display (5–60).
    MaxFps(u32),
    /// Farbausgleich für ein Display (wird auf jedes Bild angewendet, bevor es gesendet wird).
    Color {
        key: String,
        fix: de_render::ColorFix,
    },
    Grant {
        key: String,
    },
    /// Neue Liste virtueller Displays (Modell-IDs); danach wird neu gesucht.
    SetVirtual(Vec<String>),
    /// Das Fenster ist offen (`true`) oder zu. Mit offenem Fenster wird öfter nach Geräten
    /// gesucht und auf laufende Hersteller-Programme geprüft.
    Watch(bool),
    Rescan,
    Quit,
}

pub enum OpenError {
    Busy(String),
    Other(String),
}

pub struct Opened {
    pub display: Box<dyn Display + Send>,
    pub firmware: Option<String>,
}

/// Zugang zur Hardware. Tests ersetzen ihn durch virtuelle Geräte.
pub trait Backend: Send + 'static {
    fn scan(&mut self) -> Vec<DeviceInfo>;
    fn open(&mut self, info: &DeviceInfo) -> Result<Opened, OpenError>;
    fn vendor_apps(&mut self) -> Vec<String>;
    /// Virtuelle Displays ändern. Backends ohne virtuelle Displays ignorieren das.
    fn set_virtual(&mut self, _models: Vec<String>) {}
}

struct Slot {
    info: DeviceInfo,
    present: bool,
    conn: Option<Opened>,
    /// Letztes gesendetes Bild – wird nach dem Wiederanstecken erneut gesendet.
    frame: Option<RgbaImage>,
    brightness: Option<u8>,
    color: Option<de_render::ColorFix>,
    anim: Option<Box<dyn Animation>>,
    /// Wann das nächste Animationsbild fällig ist.
    due: Option<Instant>,
    /// Zeitmessung der gesendeten Bilder (nur mit `DE_FRAME_LOG`).
    stats: FrameStats,
    /// Kodiert Animationsbilder in einem eigenen Thread (falls das Display das kann).
    pipe: Option<Pipe>,
    /// Abstand zum nächsten Animationsbild (zuletzt).
    step: Duration,
}

/// Ergebnis des Kodier-Threads: das Bild (für erneutes Senden) und die kodierten Daten.
type Encoded = (
    RgbaImage,
    Result<Vec<u8>, de_devices::display::DisplayError>,
);

/// Kodier-Thread für ein Display: Während ein Bild über USB geht, wird das nächste schon
/// kodiert. Bei schnellen Animationen ist dadurch ein Bild unterwegs; bei langsamen (Sensoren,
/// Diashow) wird sofort gesendet.
struct Pipe {
    tx: std::sync::mpsc::SyncSender<(RgbaImage, Option<de_render::ColorFix>)>,
    rx: Receiver<Encoded>,
    in_flight: u32,
}

/// Ab diesem Bildabstand lohnt das Vorauskodieren nicht (und würde nur verzögern).
const PIPE_MAX_DELAY: Duration = Duration::from_millis(100);

impl Pipe {
    fn start(enc: de_devices::display::FrameEncoder) -> Option<Self> {
        let (tx, jobs) =
            std::sync::mpsc::sync_channel::<(RgbaImage, Option<de_render::ColorFix>)>(1);
        let (done, rx) = std::sync::mpsc::channel::<Encoded>();
        std::thread::Builder::new()
            .name("encode".into())
            .spawn(move || {
                while let Ok((img, color)) = jobs.recv() {
                    let t = Instant::now();
                    let r = enc(&corrected(&img, color));
                    ENCODE_US.fetch_add(t.elapsed().as_micros() as u64, Ordering::Relaxed);
                    ENCODE_SIZE.store(
                        u64::from(img.width()) << 32 | u64::from(img.height()),
                        Ordering::Relaxed,
                    );
                    if done.send((img, r)).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx,
            rx,
            in_flight: 0,
        })
    }

    /// Bild abgeben. Zurück kommen die Bilder, die jetzt gesendet werden sollen (bei
    /// `overlap` das vorige, sonst dieses).
    fn push(
        &mut self,
        img: RgbaImage,
        color: Option<de_render::ColorFix>,
        overlap: bool,
    ) -> Vec<Encoded> {
        let mut out = Vec::new();
        if self.tx.send((img, color)).is_err() {
            return out;
        }
        self.in_flight += 1;
        let keep = u32::from(overlap);
        while self.in_flight > keep {
            match self.rx.recv() {
                Ok(e) => out.push(e),
                Err(_) => break,
            }
            self.in_flight -= 1;
        }
        out
    }
}

static ENCODE_US: AtomicU64 = AtomicU64::new(0);
static ENCODE_SIZE: AtomicU64 = AtomicU64::new(0);

/// Zeiten je gesendetem Bild. Mit der Umgebungsvariable `DE_FRAME_LOG=<datei>` schreibt die
/// Engine alle 5 s eine Zeile dorthin: Bilder/s, Warten auf das nächste Bild, Senden
/// (JPEG + USB) und der Abstand zwischen zwei Bildern (Mittel und größter Wert).
#[derive(Default)]
struct FrameStats {
    since: Option<Instant>,
    last_sent: Option<Instant>,
    n: u32,
    wait: (Duration, Duration),
    send: (Duration, Duration),
    gap: (Duration, Duration),
}

impl FrameStats {
    fn add(slot: &mut (Duration, Duration), d: Duration) {
        slot.0 += d;
        slot.1 = slot.1.max(d);
    }

    fn record(&mut self, key: &str, wait: Duration, send: Duration, now: Instant) {
        // Messen ohne Neustart: Gibt es die Datei `messung` im Einstellungsordner, wird dorthin geschrieben.
        let flag = || {
            de_core::paths::config_dir()
                .map(|d| d.join("messung"))
                .filter(|p| p.exists())
                .map(std::ffi::OsString::from)
        };
        let Some(path) = std::env::var_os("DE_FRAME_LOG").or_else(flag) else {
            return;
        };
        let since = *self.since.get_or_insert(now);
        if let Some(l) = self.last_sent {
            Self::add(&mut self.gap, now - l);
        }
        self.last_sent = Some(now);
        self.n += 1;
        Self::add(&mut self.wait, wait);
        Self::add(&mut self.send, send);
        let span = now - since;
        if span >= Duration::from_secs(5) && self.n > 1 {
            let ms = |d: Duration| d.as_secs_f64() * 1000.0;
            let avg = |s: (Duration, Duration), n: u32| ms(s.0) / n as f64;
            let size = ENCODE_SIZE.load(Ordering::Relaxed);
            let line = format!(
                "kodieren {:.1} ms | {}x{} | Ersatzkodierer {}x\n{key}: {:.1} Bilder/s | warten {:.1} (max {:.1}) ms | senden {:.1} (max {:.1}) ms | Abstand {:.1} (max {:.1}) ms
",
                ENCODE_US.swap(0, Ordering::Relaxed) as f64 / 1000.0 / self.n as f64,
                size >> 32,
                size & 0xffff_ffff,
                de_devices::turzx::encode::FALLBACKS.load(Ordering::Relaxed),
                self.n as f64 / span.as_secs_f64(),
                avg(self.wait, self.n),
                ms(self.wait.1),
                avg(self.send, self.n),
                ms(self.send.1),
                avg(self.gap, self.n - 1),
                ms(self.gap.1),
            );
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = f.write_all(line.as_bytes());
            }
            *self = Self::default();
        }
    }
}

/// Feiner Windows-Zeitgeber (1 ms), solange eingeschaltet.
#[derive(Default)]
struct FineTimer(bool);

impl FineTimer {
    fn set(&mut self, on: bool) {
        if on == self.0 {
            return;
        }
        self.0 = on;
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
            if on {
                timeBeginPeriod(1);
            } else {
                timeEndPeriod(1);
            }
        }
    }
}

impl Drop for FineTimer {
    fn drop(&mut self) {
        self.set(false);
    }
}

/// Nächster Termin: im Takt bleiben, aber nie in der Vergangenheit (zu spät: sofort weiter,
/// statt eine ganze Bildzeit zu warten).
fn next_due(due: Option<Instant>, now: Instant, delay: Duration) -> Instant {
    let next = due.unwrap_or(now) + delay;
    next.max(Instant::now().max(now))
}

/// Spielraum beim Begrenzen der Bildrate.
const SLACK: Duration = Duration::from_millis(2);

pub struct Engine<B: Backend> {
    backend: B,
    slots: BTreeMap<String, Slot>,
    consent: Consent,
    consent_dir: Option<PathBuf>,
    vendor_apps: Vec<String>,
    last_report: Option<Event>,
    /// Kürzester Abstand zwischen zwei Bildern an ein Display (Bildraten-Grenze).
    min_interval: Duration,
    /// Fenster offen: öfter suchen.
    watching: bool,
}

impl<B: Backend> Engine<B> {
    pub fn new(backend: B, consent: Consent, consent_dir: Option<PathBuf>) -> Self {
        Self {
            backend,
            slots: BTreeMap::new(),
            consent,
            consent_dir,
            vendor_apps: Vec::new(),
            last_report: None,
            min_interval: Duration::from_secs(1) / 30,
            watching: true,
        }
    }

    /// Abstand bis zur nächsten Gerätesuche.
    fn scan_interval(&self) -> Duration {
        let waiting = self
            .slots
            .values()
            .any(|s| s.conn.is_none() && (s.frame.is_some() || s.anim.is_some()));
        if self.watching || waiting {
            SCAN_INTERVAL
        } else {
            SCAN_INTERVAL_IDLE
        }
    }

    /// Läuft eine schnelle Animation (feiner Zeitgeber nötig)?
    fn needs_fine_timer(&self) -> bool {
        self.slots
            .values()
            .any(|s| s.conn.is_some() && s.anim.is_some() && s.step < FINE_TIMER_BELOW)
    }

    /// Endlosschleife für den Engine-Thread.
    pub fn run(mut self, rx: Receiver<Cmd>, emit: impl Fn(Event)) {
        for e in self.scan() {
            emit(e);
        }
        let mut next_scan = Instant::now() + self.scan_interval();
        let mut fine_timer = FineTimer::default();
        loop {
            // Während schneller Animationen: Windows-Zeitgeber auf 1 ms (sonst 15,6 ms Stufen,
            // die bei 30 Bildern/s sichtbar ruckeln). Bei Sensor-Themes im Sekundentakt nicht.
            fine_timer.set(self.needs_fine_timer());
            let deadline = self.next_due().map_or(next_scan, |d| d.min(next_scan));
            let wait = deadline.saturating_duration_since(Instant::now());
            let mut events = match rx.recv_timeout(wait) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => Vec::new(),
            };
            // Auch bei vielen Befehlen hintereinander (Helligkeitsregler) laufen Suche und
            // Animationen weiter.
            let now = Instant::now();
            if now >= next_scan {
                events.extend(self.scan());
                next_scan = now + self.scan_interval();
            } else {
                // Fenster geöffnet oder Display verloren: nicht länger als nötig warten.
                next_scan = next_scan.min(now + self.scan_interval());
            }
            events.extend(self.tick(now));
            for e in events {
                emit(e);
            }
        }
    }

    /// Bearbeitet einen Befehl und liefert die entstandenen Ereignisse.
    pub fn handle(&mut self, cmd: Cmd) -> Vec<Event> {
        match cmd {
            Cmd::Show { key, frame } => self.show(&key, frame),
            Cmd::Play { key, anim } => self.play(&key, anim),
            Cmd::Brightness { key, percent } => self.brightness(&key, percent),
            Cmd::Color { key, fix } => self.color(&key, fix),
            Cmd::MaxFps(f) => {
                self.min_interval = Duration::from_secs(1) / f.clamp(5, 60);
                crate::theme_src::set_max_fps(f);
                Vec::new()
            }
            Cmd::Grant { key } => {
                let saved = match &self.consent_dir {
                    Some(dir) => self.consent.grant(dir, &key).map_err(|e| e.to_string()),
                    None => {
                        self.consent.serials.push(key.clone());
                        Ok(())
                    }
                };
                let mut ev = self.report(true);
                if let Err(detail) = saved {
                    ev.push(Event::Failed {
                        key,
                        kind: FailKind::Send,
                        detail,
                    });
                }
                ev
            }
            Cmd::SetVirtual(models) => {
                self.backend.set_virtual(models);
                self.last_report = None;
                self.scan()
            }
            Cmd::Rescan => {
                self.last_report = None;
                self.scan()
            }
            Cmd::Watch(on) => {
                let was = self.watching;
                self.watching = on;
                if on && !was { self.scan() } else { Vec::new() }
            }
            Cmd::Quit => Vec::new(),
        }
    }

    /// Fragt die Geräteliste ab, trennt verschwundene Geräte und verbindet wiederkehrende neu.
    pub fn scan(&mut self) -> Vec<Event> {
        let found = self.backend.scan();
        // Hersteller-Programme sieht man nur im Fenster; ohne Fenster nur prüfen, wenn ein
        // Display nicht verbunden ist (dann erklären sie, warum).
        if self.watching || self.slots.values().any(|s| s.present && s.conn.is_none()) {
            self.vendor_apps = self.backend.vendor_apps();
        }
        for slot in self.slots.values_mut() {
            slot.present = false;
        }
        let mut returned = Vec::new();
        for info in found {
            match self.slots.get_mut(&info.key) {
                Some(slot) => {
                    if !slot.present && slot.conn.is_none() && slot.frame.is_some() {
                        returned.push(info.key.clone());
                    }
                    slot.present = true;
                    slot.info = info;
                }
                None => {
                    self.slots.insert(
                        info.key.clone(),
                        Slot {
                            info,
                            present: true,
                            conn: None,
                            frame: None,
                            brightness: None,
                            color: None,
                            anim: None,
                            due: None,
                            stats: FrameStats::default(),
                            pipe: None,
                            step: Duration::ZERO,
                        },
                    );
                }
            }
        }
        for slot in self.slots.values_mut() {
            if !slot.present {
                slot.conn = None;
                slot.pipe = None;
            }
        }
        let mut events = Vec::new();
        for key in returned {
            if self.ensure_connected(&key).is_ok() && self.resend(&key).is_ok() {
                events.push(Event::Reconnected { key });
            }
        }
        events.extend(self.report(false));
        events
    }

    fn show(&mut self, key: &str, frame: RgbaImage) -> Vec<Event> {
        let Some(slot) = self.slots.get_mut(key) else {
            return vec![fail(key, FailKind::Missing, String::new())];
        };
        slot.frame = Some(frame);
        slot.anim = None;
        slot.pipe = None;
        slot.due = None;
        let mut ev = match self.ensure_connected(key).and_then(|_| self.resend(key)) {
            Ok(()) => vec![Event::Shown { key: key.into() }],
            Err(e) => vec![e],
        };
        ev.extend(self.report(false));
        ev
    }

    fn play(&mut self, key: &str, anim: Box<dyn Animation>) -> Vec<Event> {
        let Some(slot) = self.slots.get_mut(key) else {
            return vec![fail(key, FailKind::Missing, String::new())];
        };
        slot.anim = None;
        slot.pipe = None;
        slot.due = None;
        if let Err(e) = self.ensure_connected(key) {
            let mut ev = vec![e];
            ev.extend(self.report(false));
            return ev;
        }
        let slot = self.slots.get_mut(key).expect("Slot existiert");
        slot.anim = Some(anim);
        let mut ev = Vec::new();
        match self.advance(key, Instant::now()) {
            None => ev.push(Event::Shown { key: key.into() }),
            Some(e) => ev.push(e),
        }
        ev.extend(self.report(false));
        ev
    }

    /// Wann das nächste Animationsbild fällig ist (über alle Displays).
    pub fn next_due(&self) -> Option<Instant> {
        self.slots
            .values()
            .filter(|s| s.conn.is_some() && s.anim.is_some())
            .filter_map(|s| s.due)
            .min()
    }

    /// Sendet alle fälligen Animationsbilder. Ohne Verbindung pausiert eine Animation.
    pub fn tick(&mut self, now: Instant) -> Vec<Event> {
        let keys: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, s)| {
                s.conn.is_some() && s.anim.is_some() && s.due.is_some_and(|d| d <= now)
            })
            .map(|(k, _)| k.clone())
            .collect();
        let mut ev = Vec::new();
        let mut changed = false;
        for key in keys {
            if let Some(e) = self.advance(&key, now) {
                changed = true;
                ev.push(e);
            }
        }
        if changed {
            ev.extend(self.report(false));
        }
        ev
    }

    /// Holt das nächste Bild der Animation und sendet es. `None` = alles gut.
    fn advance(&mut self, key: &str, now: Instant) -> Option<Event> {
        let slot = self.slots.get_mut(key)?;
        let anim = slot.anim.as_mut()?;
        // Bildrate begrenzen: Bilder überspringen, bis die Mindestzeit erreicht ist (so läuft
        // ein Video nicht langsamer, es zeigt nur weniger Bilder).
        let min = self.min_interval;
        let t_wait = Instant::now();
        let mut got: Option<(RgbaImage, Duration)> = None;
        let mut total = Duration::ZERO;
        for _ in 0..240 {
            match anim.next() {
                Ok((img, d)) => {
                    total += d;
                    got = Some((img, total));
                    // Etwas Spielraum: 33 ms bei 30 Bildern/s (33,3 ms) zählt als genug,
                    // sonst fiele jedes zweite Bild weg.
                    if total + SLACK >= min {
                        break;
                    }
                }
                Err(detail) => {
                    slot.anim = None;
                    slot.pipe = None;
                    slot.due = None;
                    return Some(fail(key, FailKind::Media, detail));
                }
            }
        }
        let (img, delay) = got?;
        let live = anim.live();
        slot.step = delay;
        // Unverändertes Bild (Sensorwerte gleich geblieben): nicht neu kodieren und senden.
        // Nur ohne Bild in der Kodier-Warteschlange, sonst bliebe dort ein anderes stehen.
        let pipe_idle = slot.pipe.as_ref().is_none_or(|p| p.in_flight == 0);
        if pipe_idle && slot.conn.is_some() && slot.frame.as_ref() == Some(&img) {
            slot.due = Some(next_due(slot.due, now, delay));
            return None;
        }
        let waited = t_wait.elapsed();
        let conn = slot.conn.as_mut()?;
        let t_send = Instant::now();
        if slot.pipe.is_none()
            && let Some(enc) = conn.display.frame_encoder()
        {
            slot.pipe = Pipe::start(enc);
        }
        let sent = match slot.pipe.as_mut() {
            Some(pipe) => {
                let mut r = Ok(());
                for (img, data) in pipe.push(img, slot.color, !live && delay < PIPE_MAX_DELAY) {
                    r = data.and_then(|d| conn.display.show_encoded(&d));
                    slot.frame = Some(img);
                    if r.is_err() {
                        break;
                    }
                }
                r
            }
            None => {
                let r = conn.display.show_frame(&corrected(&img, slot.color));
                slot.frame = Some(img);
                r
            }
        };
        slot.stats
            .record(key, waited, t_send.elapsed(), Instant::now());
        // Takt halten; ist das Senden zu langsam, wird übersprungen statt nachgeholt.
        slot.due = Some(next_due(slot.due, now, delay));
        match sent {
            Ok(()) => None,
            Err(e) => {
                slot.conn = None;
                slot.pipe = None;
                Some(fail(key, FailKind::Send, e.to_string()))
            }
        }
    }

    /// Farbausgleich merken und das letzte Bild neu senden (ohne Animation: sonst kommt das
    /// nächste Bild ohnehin gleich).
    fn color(&mut self, key: &str, fix: de_render::ColorFix) -> Vec<Event> {
        let Some(slot) = self.slots.get_mut(key) else {
            return Vec::new();
        };
        if slot.color == Some(fix) {
            return Vec::new();
        }
        slot.color = Some(fix);
        if slot.conn.is_none() || slot.anim.is_some() || slot.frame.is_none() {
            return Vec::new();
        }
        match self.resend(key) {
            Ok(()) => Vec::new(),
            Err(e) => vec![e],
        }
    }

    fn brightness(&mut self, key: &str, percent: u8) -> Vec<Event> {
        let percent = percent.min(100);
        let Some(slot) = self.slots.get_mut(key) else {
            return vec![fail(key, FailKind::Missing, String::new())];
        };
        slot.brightness = Some(percent);
        // Ohne gesendetes Bild wird nur vorgemerkt; verbunden wird erst beim Anzeigen.
        if slot.conn.is_none() {
            return Vec::new();
        }
        let conn = slot.conn.as_mut().expect("geprüft");
        match conn.display.set_brightness(percent) {
            Ok(()) => Vec::new(),
            Err(e) => {
                slot.conn = None;
                slot.pipe = None;
                let mut ev = vec![fail(key, FailKind::Send, e.to_string())];
                ev.extend(self.report(false));
                ev
            }
        }
    }

    fn ensure_connected(&mut self, key: &str) -> Result<(), Event> {
        let slot = self.slots.get_mut(key).expect("Slot existiert");
        if slot.conn.is_some() {
            return Ok(());
        }
        if !slot.present {
            return Err(fail(key, FailKind::Missing, String::new()));
        }
        let Some(model) = &slot.info.model else {
            return Err(fail(key, FailKind::Unsupported, String::new()));
        };
        if model.status == Status::Ungeprueft && !slot.info.is_virtual && !self.consent.has(key) {
            return Err(fail(key, FailKind::NeedsConsent, String::new()));
        }
        match self.backend.open(&slot.info) {
            Ok(o) => {
                slot.conn = Some(o);
                Ok(())
            }
            Err(OpenError::Busy(d)) => Err(fail(key, FailKind::Busy, d)),
            Err(OpenError::Other(d)) => Err(fail(key, FailKind::Send, d)),
        }
    }

    /// Sendet Helligkeit (falls gesetzt) und letztes Bild über die bestehende Verbindung.
    fn resend(&mut self, key: &str) -> Result<(), Event> {
        let slot = self.slots.get_mut(key).expect("Slot existiert");
        let conn = slot.conn.as_mut().expect("verbunden");
        let mut result = Ok(());
        if let Some(b) = slot.brightness {
            result = conn.display.set_brightness(b);
        }
        if result.is_ok()
            && let Some(f) = &slot.frame
        {
            result = conn.display.show(&corrected(f, slot.color));
        }
        result.map_err(|e| {
            slot.conn = None;
            slot.pipe = None;
            fail(key, FailKind::Send, e.to_string())
        })
    }

    /// Meldet die Geräteliste, wenn sie sich geändert hat (oder `force`).
    fn report(&mut self, force: bool) -> Vec<Event> {
        let devices = self
            .slots
            .values()
            .filter(|s| s.present)
            .map(|s| DeviceState {
                info: s.info.clone(),
                present: s.present,
                connected: s.conn.is_some(),
                firmware: s.conn.as_ref().and_then(|c| c.firmware.clone()),
                has_consent: self.consent.has(&s.info.key),
            })
            .collect();
        let ev = Event::Devices {
            devices,
            vendor_apps: self.vendor_apps.clone(),
        };
        if !force && self.last_report.as_ref() == Some(&ev) {
            return Vec::new();
        }
        self.last_report = Some(ev.clone());
        vec![ev]
    }
}

/// Bild mit Farbausgleich (ohne Ausgleich unverändert, ohne Kopie).
fn corrected(img: &RgbaImage, fix: Option<de_render::ColorFix>) -> std::borrow::Cow<'_, RgbaImage> {
    match fix {
        Some(f) if !f.is_identity() => {
            let mut out = img.clone();
            f.apply(&mut out);
            std::borrow::Cow::Owned(out)
        }
        _ => std::borrow::Cow::Borrowed(img),
    }
}

fn fail(key: &str, kind: FailKind, detail: String) -> Event {
    Event::Failed {
        key: key.into(),
        kind,
        detail,
    }
}
