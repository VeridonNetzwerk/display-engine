// SPDX-License-Identifier: GPL-3.0-or-later
use de_core::consent::Consent;
use de_devices::catalog::{Catalog, Model, Status};
use de_devices::display::{Display, DisplayError};
use de_ui::engine::{
    Animation, Backend, Cmd, DeviceInfo, Engine, Event, FailKind, OpenError, Opened,
};
use image::RgbaImage;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Log {
    present: Vec<DeviceInfo>,
    opens: usize,
    shown: Vec<String>,
    shown_px: Vec<[u8; 4]>,
    brightness: Vec<(String, u8)>,
    frames: Vec<u8>,
    busy: bool,
    fail_frames: bool,
}

struct FakeBackend(Arc<Mutex<Log>>);

struct FakeDisplay {
    key: String,
    model: Model,
    log: Arc<Mutex<Log>>,
}

impl Display for FakeDisplay {
    fn model(&self) -> &Model {
        &self.model
    }
    fn show(&mut self, f: &RgbaImage) -> Result<(), DisplayError> {
        let mut l = self.log.lock().unwrap();
        l.shown.push(self.key.clone());
        l.shown_px.push(f.get_pixel(0, 0).0);
        Ok(())
    }
    fn show_frame(&mut self, f: &RgbaImage) -> Result<(), DisplayError> {
        let mut l = self.log.lock().unwrap();
        if l.fail_frames {
            return Err(DisplayError::Transport("weg".into()));
        }
        l.frames.push(f.get_pixel(0, 0).0[0]);
        Ok(())
    }
    fn set_brightness(&mut self, p: u8) -> Result<(), DisplayError> {
        self.log
            .lock()
            .unwrap()
            .brightness
            .push((self.key.clone(), p));
        Ok(())
    }
}

impl Backend for FakeBackend {
    fn scan(&mut self) -> Vec<DeviceInfo> {
        self.0.lock().unwrap().present.clone()
    }
    fn open(&mut self, info: &DeviceInfo) -> Result<Opened, OpenError> {
        let mut log = self.0.lock().unwrap();
        if log.busy {
            return Err(OpenError::Busy("belegt".into()));
        }
        log.opens += 1;
        Ok(Opened {
            display: Box::new(FakeDisplay {
                key: info.key.clone(),
                model: info.model.clone().unwrap(),
                log: self.0.clone(),
            }),
            firmware: Some("V1.0".into()),
        })
    }
    fn vendor_apps(&mut self) -> Vec<String> {
        Vec::new()
    }
}

fn model(id: &str) -> Model {
    Catalog::builtin().find(id).unwrap().clone()
}

fn dev(key: &str, model_id: Option<&str>) -> DeviceInfo {
    DeviceInfo {
        key: key.into(),
        model: model_id.map(model),
        product: None,
        usb_id: Some((0x1cbe, 0x0092)),
        is_virtual: false,
    }
}

fn setup(devs: Vec<DeviceInfo>) -> (Engine<FakeBackend>, Arc<Mutex<Log>>) {
    let log = Arc::new(Mutex::new(Log {
        present: devs,
        ..Log::default()
    }));
    let mut e = Engine::new(FakeBackend(log.clone()), Consent::default(), None);
    e.scan();
    (e, log)
}

fn frame() -> RgbaImage {
    RgbaImage::new(480, 1920)
}

fn failed_kind(ev: &[Event]) -> Option<FailKind> {
    ev.iter().find_map(|e| match e {
        Event::Failed { kind, .. } => Some(*kind),
        _ => None,
    })
}

#[test]
fn scan_reports_devices_without_opening_them() {
    let log = Arc::new(Mutex::new(Log {
        present: vec![dev("A", Some("turzx-9.2-usb"))],
        ..Log::default()
    }));
    let mut e = Engine::new(FakeBackend(log.clone()), Consent::default(), None);
    let ev = e.scan();
    assert!(
        matches!(&ev[0], Event::Devices { devices, .. } if devices.len() == 1 && !devices[0].connected)
    );
    assert_eq!(log.lock().unwrap().opens, 0);
    // Unveränderte Liste wird nicht erneut gemeldet.
    assert!(e.scan().is_empty());
}

#[test]
fn show_connects_once_and_sends() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    let ev = e.handle(Cmd::Show {
        key: "A".into(),
        frame: frame(),
    });
    assert!(ev.contains(&Event::Shown { key: "A".into() }));
    e.handle(Cmd::Show {
        key: "A".into(),
        frame: frame(),
    });
    let l = log.lock().unwrap();
    assert_eq!(l.opens, 1);
    assert_eq!(l.shown.len(), 2);
}

#[test]
fn replug_resends_frame_and_brightness() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    e.handle(Cmd::Brightness {
        key: "A".into(),
        percent: 30,
    });
    e.handle(Cmd::Show {
        key: "A".into(),
        frame: frame(),
    });
    let saved = log.lock().unwrap().present.clone();
    log.lock().unwrap().present.clear();
    e.scan();
    log.lock().unwrap().present = saved;
    let ev = e.scan();
    assert!(
        ev.contains(&Event::Reconnected { key: "A".into() }),
        "{ev:?}"
    );
    let l = log.lock().unwrap();
    assert_eq!(l.opens, 2);
    assert_eq!(l.shown.len(), 2);
    assert_eq!(l.brightness.last(), Some(&("A".to_string(), 30)));
}

#[test]
fn color_correction_is_applied_and_resent() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    let f = RgbaImage::from_pixel(480, 1920, image::Rgba([200, 100, 200, 255]));
    e.handle(Cmd::Show {
        key: "A".into(),
        frame: f,
    });
    e.handle(Cmd::Color {
        key: "A".into(),
        fix: de_render::ColorFix {
            gain: [1.0, 1.0, 0.5],
            ..Default::default()
        },
    });
    let l = log.lock().unwrap();
    assert_eq!(l.shown_px.first(), Some(&[200, 100, 200, 255]));
    assert_eq!(l.shown_px.last(), Some(&[200, 100, 100, 255]));
}

#[test]
fn brightness_before_any_image_does_not_open_the_device() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    assert!(
        e.handle(Cmd::Brightness {
            key: "A".into(),
            percent: 50
        })
        .is_empty()
    );
    assert_eq!(log.lock().unwrap().opens, 0);
}

#[test]
fn unverified_model_needs_consent_before_opening() {
    let m = Catalog::builtin()
        .models()
        .iter()
        .find(|m| m.status == Status::Ungeprueft)
        .unwrap()
        .clone();
    let f = RgbaImage::new(m.framebuffer.width, m.framebuffer.height);
    let (mut e, log) = setup(vec![dev("U", Some(&m.id))]);
    let ev = e.handle(Cmd::Show {
        key: "U".into(),
        frame: f.clone(),
    });
    assert_eq!(failed_kind(&ev), Some(FailKind::NeedsConsent));
    assert_eq!(log.lock().unwrap().opens, 0);
    e.handle(Cmd::Grant { key: "U".into() });
    let ev = e.handle(Cmd::Show {
        key: "U".into(),
        frame: f,
    });
    assert!(ev.contains(&Event::Shown { key: "U".into() }), "{ev:?}");
}

#[test]
fn unknown_device_is_never_opened() {
    let (mut e, log) = setup(vec![dev("X", None)]);
    let ev = e.handle(Cmd::Show {
        key: "X".into(),
        frame: frame(),
    });
    assert_eq!(failed_kind(&ev), Some(FailKind::Unsupported));
    assert_eq!(log.lock().unwrap().opens, 0);
}

#[test]
fn busy_device_reports_busy() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    log.lock().unwrap().busy = true;
    let ev = e.handle(Cmd::Show {
        key: "A".into(),
        frame: frame(),
    });
    assert_eq!(failed_kind(&ev), Some(FailKind::Busy));
}

#[test]
fn missing_device_reports_missing() {
    let (mut e, _log) = setup(vec![]);
    let ev = e.handle(Cmd::Show {
        key: "weg".into(),
        frame: frame(),
    });
    assert_eq!(failed_kind(&ev), Some(FailKind::Missing));
}

/// Zählt 0, 1, 2 … (im roten Kanal), jedes Bild 50 ms; nach `fail_at` Bildern ein Fehler.
struct Counter {
    n: u8,
    fail_at: Option<u8>,
}

impl Animation for Counter {
    fn next(&mut self) -> Result<(RgbaImage, Duration), String> {
        if Some(self.n) == self.fail_at {
            return Err("Datei kaputt".into());
        }
        let img = RgbaImage::from_pixel(480, 1920, image::Rgba([self.n, 0, 0, 255]));
        self.n += 1;
        Ok((img, Duration::from_millis(50)))
    }
}

fn play(e: &mut Engine<FakeBackend>, fail_at: Option<u8>) -> Vec<Event> {
    e.handle(Cmd::Play {
        key: "A".into(),
        anim: Box::new(Counter { n: 0, fail_at }),
    })
}

#[test]
fn play_sends_first_frame_then_frames_when_due() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    let t0 = Instant::now();
    let ev = play(&mut e, None);
    assert!(ev.contains(&Event::Shown { key: "A".into() }));
    assert_eq!(log.lock().unwrap().frames, vec![0]);
    let due = e.next_due().expect("Animation läuft");
    assert!(due >= t0 + Duration::from_millis(45));
    // Zu früh: nichts.
    assert!(e.tick(t0).is_empty());
    assert_eq!(log.lock().unwrap().frames, vec![0]);
    e.tick(due);
    e.tick(due + Duration::from_millis(50));
    assert_eq!(log.lock().unwrap().frames, vec![0, 1, 2]);
    // Weitere Bilder melden kein neues „Gezeigt“.
    assert!(e.tick(due + Duration::from_millis(100)).is_empty());
}

#[test]
fn slow_sending_skips_ahead_instead_of_bursting() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    play(&mut e, None);
    let late = Instant::now() + Duration::from_secs(5);
    e.tick(late);
    assert_eq!(
        log.lock().unwrap().frames.len(),
        2,
        "ein Bild pro Takt, kein Nachholen"
    );
    // Zu spät: das nächste Bild gleich danach, aber nicht schon in der Vergangenheit fällig
    // (sonst würden verpasste Bilder nachgeholt).
    assert!(e.next_due().unwrap() >= late);
    e.tick(late);
    assert_eq!(log.lock().unwrap().frames.len(), 3, "ein Bild je Takt");
}

#[test]
fn show_stops_animation() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    play(&mut e, None);
    e.handle(Cmd::Show {
        key: "A".into(),
        frame: frame(),
    });
    assert_eq!(e.next_due(), None);
    e.tick(Instant::now() + Duration::from_secs(1));
    assert_eq!(log.lock().unwrap().frames.len(), 1);
}

#[test]
fn broken_animation_stops_with_media_error() {
    let (mut e, _log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    play(&mut e, Some(1));
    let ev = e.tick(Instant::now() + Duration::from_secs(1));
    assert_eq!(failed_kind(&ev), Some(FailKind::Media));
    assert_eq!(e.next_due(), None);
}

#[test]
fn animation_pauses_while_unplugged_and_continues_after() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    play(&mut e, None);
    log.lock().unwrap().fail_frames = true;
    let ev = e.tick(Instant::now() + Duration::from_secs(1));
    assert_eq!(failed_kind(&ev), Some(FailKind::Send));
    // Ohne Verbindung wird nicht weiter gesendet und nichts gemeldet.
    assert!(e.tick(Instant::now() + Duration::from_secs(2)).is_empty());
    log.lock().unwrap().fail_frames = false;
    let saved = log.lock().unwrap().present.clone();
    log.lock().unwrap().present.clear();
    e.scan();
    log.lock().unwrap().present = saved;
    let ev = e.scan();
    assert!(
        ev.contains(&Event::Reconnected { key: "A".into() }),
        "{ev:?}"
    );
    e.tick(Instant::now() + Duration::from_secs(3));
    assert_eq!(log.lock().unwrap().frames.len(), 2);
}

#[test]
fn play_on_unverified_without_consent_never_opens() {
    let (mut e, log) = setup(vec![dev("A", None)]);
    let ev = play(&mut e, None);
    assert_eq!(failed_kind(&ev), Some(FailKind::Unsupported));
    assert_eq!(e.next_due(), None);
    assert_eq!(log.lock().unwrap().opens, 0);
}

/// Mehrere virtuelle Displays mit dem echten Backend (ohne USB): jedes bekommt sein Bild,
/// und nach dem Entfernen ist eines weg.
#[test]
fn several_virtual_displays_run_side_by_side() {
    use de_ui::backend::UsbBackend;
    let list = vec![
        "turzx-9.2-usb".to_string(),
        "turzx-1.6-usb".to_string(),
        "turzx-9.2-usb".to_string(),
    ];
    let mut e = Engine::new(UsbBackend::new(list, false), Consent::default(), None);
    let keys = |ev: &[Event]| -> Vec<String> {
        ev.iter()
            .find_map(|x| match x {
                Event::Devices { devices, .. } => {
                    Some(devices.iter().map(|d| d.info.key.clone()).collect())
                }
                _ => None,
            })
            .unwrap_or_default()
    };
    let ev = e.scan();
    assert_eq!(
        keys(&ev),
        [
            "virtual:turzx-1.6-usb",
            "virtual:turzx-9.2-usb",
            "virtual:turzx-9.2-usb#2"
        ]
    );
    let fb = |id: &str| Catalog::builtin().find(id).unwrap().framebuffer;
    let (b9, b1) = (fb("turzx-9.2-usb"), fb("turzx-1.6-usb"));
    let big = |c| RgbaImage::from_pixel(b9.width, b9.height, image::Rgba([c, 0, 0, 255]));
    let small = RgbaImage::from_pixel(b1.width, b1.height, image::Rgba([0, 9, 0, 255]));
    for (k, f) in [
        ("virtual:turzx-9.2-usb", big(1)),
        ("virtual:turzx-9.2-usb#2", big(2)),
        ("virtual:turzx-1.6-usb", small),
    ] {
        let ev = e.handle(Cmd::Show {
            key: k.into(),
            frame: f,
        });
        assert!(
            ev.iter()
                .any(|x| matches!(x, Event::Shown { key } if key == k)),
            "{k}: {ev:?}"
        );
    }
    // Ein virtuelles Display entfernen: es verschwindet aus der Liste.
    let ev = e.handle(Cmd::SetVirtual(vec![
        "turzx-9.2-usb".into(),
        "turzx-1.6-usb".into(),
    ]));
    assert_eq!(
        keys(&ev),
        ["virtual:turzx-1.6-usb", "virtual:turzx-9.2-usb"]
    );
    let ev = e.handle(Cmd::Show {
        key: "virtual:turzx-9.2-usb#2".into(),
        frame: big(3),
    });
    assert_eq!(failed_kind(&ev), Some(FailKind::Missing));
}

/// Bilder alle 33 ms bei einer Grenze von 30 Bildern/s (33,3 ms): kein Bild darf wegfallen.
struct Every33;

impl Animation for Every33 {
    fn next(&mut self) -> Result<(RgbaImage, Duration), String> {
        Ok((
            RgbaImage::from_pixel(480, 1920, image::Rgba([1, 0, 0, 255])),
            Duration::from_millis(33),
        ))
    }
}

#[test]
fn frames_just_under_the_limit_are_not_halved() {
    let (mut e, _log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    e.handle(Cmd::MaxFps(30));
    let t0 = Instant::now();
    e.handle(Cmd::Play {
        key: "A".into(),
        anim: Box::new(Every33),
    });
    let due = e.next_due().unwrap();
    assert!(
        due < t0 + Duration::from_millis(50),
        "nächstes Bild nach 33 ms, nicht nach 66 ms"
    );
}

/// Liefert zweimal dasselbe Bild, dann ein anderes (wie ein Sensor-Theme, dessen Werte sich
/// erst nach einer Weile ändern).
struct SameThenNew(u8);

impl Animation for SameThenNew {
    fn next(&mut self) -> Result<(RgbaImage, Duration), String> {
        self.0 += 1;
        let v = if self.0 <= 3 { 7 } else { 9 };
        Ok((
            RgbaImage::from_pixel(480, 1920, image::Rgba([v, 0, 0, 255])),
            Duration::from_secs(1),
        ))
    }
}

#[test]
fn unchanged_frames_are_not_sent_again() {
    let (mut e, log) = setup(vec![dev("A", Some("turzx-9.2-usb"))]);
    e.handle(Cmd::Play {
        key: "A".into(),
        anim: Box::new(SameThenNew(0)),
    });
    assert_eq!(log.lock().unwrap().frames, vec![7]);
    for _ in 0..3 {
        let due = e.next_due().expect("läuft weiter");
        e.tick(due);
    }
    assert_eq!(
        log.lock().unwrap().frames,
        vec![7, 9],
        "gleiche Bilder nicht erneut, das geänderte sofort"
    );
    assert!(e.next_due().is_some(), "Takt läuft auch ohne Senden weiter");
}
