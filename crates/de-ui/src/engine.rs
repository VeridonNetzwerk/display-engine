// SPDX-License-Identifier: GPL-3.0-or-later
//! Engine: owns all displays, sends images, reconnects after unplugging and plugging in.
//!
//! Runs in its own thread. The UI sends `Cmd`s and receives `Event`s. Connection is only
//! established on the first send; devices outside the catalog are never opened, unverified models
//! only after consent.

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
/// Search interval when nobody is watching (window closed) and no display is waiting to resume.
/// Saves compute time permanently (a search costs a few milliseconds).
pub const SCAN_INTERVAL_IDLE: Duration = Duration::from_secs(10);
/// From this image interval the fine Windows timer is not needed (sensor themes, slideshows). The
/// fine timer costs system-wide power.
const FINE_TIMER_BELOW: Duration = Duration::from_millis(100);

/// A found device (or the virtual display).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    pub key: String,
    pub model: Option<Model>,
    pub product: Option<String>,
    pub usb_id: Option<(u16, u16)>,
    pub is_virtual: bool,
}

/// What the UI knows about a device.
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
    /// Model unverified, user has not yet consented.
    NeedsConsent,
    /// Device is not in the catalog – never described.
    Unsupported,
    /// Device is not (longer) connected.
    Missing,
    /// Opening not possible, usually because the manufacturer app is running.
    Busy,
    /// Send failed.
    Send,
    /// GIF or video cannot be (further) read.
    Media,
}

/// A running animation: delivers finished images at image-buffer size and how long each one stays.
/// Runs in the engine thread.
pub trait Animation: Send {
    fn next(&mut self) -> Result<(RgbaImage, Duration), String>;

    /// Shows something that must be visible immediately (equalizer): nothing rendered or encoded in
    /// advance.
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
    /// Plays an animation until another image or another animation arrives.
    Play {
        key: String,
        anim: Box<dyn Animation>,
    },
    Brightness {
        key: String,
        percent: u8,
    },
    /// At most this many images per second to each display (5–60).
    MaxFps(u32),
    /// Color balance for a display (applied to every image before it is sent).
    Color {
        key: String,
        fix: de_render::ColorFix,
    },
    Grant {
        key: String,
    },
    /// New list of virtual displays (model IDs); afterwards a new search is performed.
    SetVirtual(Vec<String>),
    /// The window is open (`true`) or closed. With the window open, devices are searched more often
    /// and running manufacturer programs are checked.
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

/// Access to hardware. Tests replace it with virtual devices.
pub trait Backend: Send + 'static {
    fn scan(&mut self) -> Vec<DeviceInfo>;
    fn open(&mut self, info: &DeviceInfo) -> Result<Opened, OpenError>;
    fn vendor_apps(&mut self) -> Vec<String>;
    /// Change virtual displays. Backends without virtual displays ignore this.
    fn set_virtual(&mut self, _models: Vec<String>) {}
}

struct Slot {
    info: DeviceInfo,
    present: bool,
    conn: Option<Opened>,
    /// Last sent image – is sent again after reconnecting.
    frame: Option<RgbaImage>,
    brightness: Option<u8>,
    color: Option<de_render::ColorFix>,
    anim: Option<Box<dyn Animation>>,
    /// When the next animation image is due.
    due: Option<Instant>,
    /// Timing measurement of sent images (only with `DE_FRAME_LOG`).
    stats: FrameStats,
    /// Encodes animation images in its own thread (if the display can do that).
    pipe: Option<Pipe>,
    /// Interval to the next animation image (last one).
    step: Duration,
}

/// Result of the encoding thread: the image (for re-sending) and the encoded data.
type Encoded = (
    RgbaImage,
    Result<Vec<u8>, de_devices::display::DisplayError>,
);

/// Encoding thread for a display: while one image goes over USB, the next one is already being
/// encoded. With fast animations this keeps one image in transit; with slow ones (sensors,
/// slideshow) it is sent immediately.
struct Pipe {
    tx: std::sync::mpsc::SyncSender<(RgbaImage, Option<de_render::ColorFix>)>,
    rx: Receiver<Encoded>,
    in_flight: u32,
}

/// From this image interval pre-encoding is not worthwhile (and would only delay).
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

    /// Deliver image. The images that are to be sent now come back (with
    /// `overlap` the previous one, otherwise this one).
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

/// Times per sent image. With the environment variable `DE_FRAME_LOG=<file>` the engine writes a
/// line there every 5 s: images/s, waiting for the next image, sending (JPEG + USB) and the
/// interval between two images (mean and largest value).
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
        // Measure without restarting: if the file `messung` exists in the settings folder, it is
        // written there.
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

/// Fine Windows timer (1 ms), as long as it is enabled.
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

/// Next deadline: stay on the beat, but never in the past (too late: continue immediately, instead
/// of waiting a whole image period).
fn next_due(due: Option<Instant>, now: Instant, delay: Duration) -> Instant {
    let next = due.unwrap_or(now) + delay;
    next.max(Instant::now().max(now))
}

/// Leeway when limiting the image rate.
const SLACK: Duration = Duration::from_millis(2);

pub struct Engine<B: Backend> {
    backend: B,
    slots: BTreeMap<String, Slot>,
    consent: Consent,
    consent_dir: Option<PathBuf>,
    vendor_apps: Vec<String>,
    last_report: Option<Event>,
    /// Shortest interval between two images to a display (image-rate limit).
    min_interval: Duration,
    /// Window open: search more often.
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

    /// Interval until the next device search.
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

    /// Is a fast animation running (fine timer needed)?
    fn needs_fine_timer(&self) -> bool {
        self.slots
            .values()
            .any(|s| s.conn.is_some() && s.anim.is_some() && s.step < FINE_TIMER_BELOW)
    }

    /// Endless loop for the engine thread.
    pub fn run(mut self, rx: Receiver<Cmd>, emit: impl Fn(Event)) {
        for e in self.scan() {
            emit(e);
        }
        let mut next_scan = Instant::now() + self.scan_interval();
        let mut fine_timer = FineTimer::default();
        loop {
            // During fast animations: Windows timer to 1 ms (otherwise 15.6 ms steps, which stutter
            // visibly at 30 images/s). Not for sensor themes at one-second intervals.
            fine_timer.set(self.needs_fine_timer());
            let deadline = self.next_due().map_or(next_scan, |d| d.min(next_scan));
            let wait = deadline.saturating_duration_since(Instant::now());
            let mut events = match rx.recv_timeout(wait) {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => Vec::new(),
            };
            // Search and animations keep running even with many commands in a row (brightness
            // control).
            let now = Instant::now();
            if now >= next_scan {
                events.extend(self.scan());
                next_scan = now + self.scan_interval();
            } else {
                // Window opened or display lost: don't wait longer than necessary.
                next_scan = next_scan.min(now + self.scan_interval());
            }
            events.extend(self.tick(now));
            for e in events {
                emit(e);
            }
        }
    }

    /// Processes a command and returns the resulting events.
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

    /// Queries the device list, detaches vanished devices and reconnects returning ones.
    pub fn scan(&mut self) -> Vec<Event> {
        let found = self.backend.scan();
        // Vendor programs are only visible in the window; without a window only check when a
        // display is not connected (then they explain why).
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

    /// When the next animation image is due (across all displays).
    pub fn next_due(&self) -> Option<Instant> {
        self.slots
            .values()
            .filter(|s| s.conn.is_some() && s.anim.is_some())
            .filter_map(|s| s.due)
            .min()
    }

    /// Sends all due animation images. Without a connection an animation pauses.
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

    /// Fetches the next image of the animation and sends it. `None` = all fine.
    fn advance(&mut self, key: &str, now: Instant) -> Option<Event> {
        let slot = self.slots.get_mut(key)?;
        let anim = slot.anim.as_mut()?;
        // Limit the image rate: skip images until the minimum interval is reached (so a video
        // doesn't run slower, it just shows fewer images).
        let min = self.min_interval;
        let t_wait = Instant::now();
        let mut got: Option<(RgbaImage, Duration)> = None;
        let mut total = Duration::ZERO;
        for _ in 0..240 {
            match anim.next() {
                Ok((img, d)) => {
                    total += d;
                    got = Some((img, total));
                    // Some leeway: 33 ms at 30 images/s (33.3 ms) counts as enough, otherwise every
                    // second image would be dropped.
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
        // Unchanged image (sensor values stayed the same): don't re-encode and send. Only without
        // an image in the encode queue, otherwise another one would stay there.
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
        // Keep the beat; if sending is too slow, it is skipped instead of catching up.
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

    /// Remember the color balance and resend the last image (without animation: otherwise the next
    /// image comes anyway right away).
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
        // Without a sent image it is only queued; connecting happens only when displaying.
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

    /// Sends brightness (if set) and the last image over the existing connection.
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

    /// Reports the device list when it has changed (or `force`).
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

/// Image with color correction (unchanged without correction, without copy).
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
