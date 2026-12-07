// SPDX-License-Identifier: GPL-3.0-or-later
//! Einstellungsseite „Sensoren“: Zustand des PawnIO-Treibers, Ort für das Wetter.

use super::*;
use crate::{MapTile, St};
use de_core::settings::{WeatherMode, WeatherPlace};
use de_sensors::CpuDriver;
use de_ui::weather::{self, Config};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::{HashMap, HashSet};

/// Kartenkachel (Zoom, x, y).
type TileKey = (u8, u32, u32);
/// Höchstens so viele Kacheln laden gleichzeitig / bleiben im Speicher.
const MAP_PARALLEL: usize = 4;
const MAP_CACHE: usize = 400;

/// Karte zum Wählen des Wetter-Orts (OpenStreetMap-Kacheln, nur im Speicher).
pub struct MapState {
    /// Mitte als Weltpixel bei `zoom`
    center: (f64, f64),
    zoom: u8,
    size: (f64, f64),
    tiles: HashMap<TileKey, Image>,
    loading: HashSet<TileKey>,
    failed: HashSet<TileKey>,
    drag_from: Option<(f64, f64)>,
    dragged: f64,
    ready: bool,
}

impl Default for MapState {
    fn default() -> Self {
        Self {
            center: weather::to_px(51.0, 10.0, 5),
            zoom: 5,
            size: (600.0, 320.0),
            tiles: HashMap::new(),
            loading: HashSet::new(),
            failed: HashSet::new(),
            drag_from: None,
            dragged: 0.0,
            ready: false,
        }
    }
}

#[derive(Default)]
pub struct State {
    tx: Option<Sender<Config>>,
    results: Vec<WeatherPlace>,
    /// Treiberzustand; einmal je Programmlauf geprüft (nach der Installation braucht es
    /// ohnehin einen Neustart).
    driver: Option<CpuDriver>,
    busy: bool,
    /// Meldung der letzten Suche (z. B. nichts gefunden).
    message: Option<String>,
    /// PawnIO-Setup läuft gerade.
    installing: bool,
    /// Treiber wird gerade gesucht (eigener Faden, sichtbar in der Oberfläche).
    checking: bool,
    map: MapState,
    /// Zähler für die verzögerte Suche beim Tippen
    typed: u64,
    locating: bool,
}

/// Das offizielle PawnIO-Setup, das der Installer neben das Programm legt.
fn pawnio_setup() -> Option<std::path::PathBuf> {
    let p = std::env::current_exe()
        .ok()?
        .parent()?
        .join("PawnIO_setup.exe");
    p.is_file().then_some(p)
}

fn mode_index(m: WeatherMode) -> i32 {
    match m {
        WeatherMode::Auto => 0,
        WeatherMode::Manual => 1,
        WeatherMode::Off => 2,
    }
}

impl App {
    fn weather_config(&self) -> Config {
        Config {
            mode: self.settings.weather_mode,
            place: self.settings.weather_place.clone(),
            german: self.settings.language == Language::De,
        }
    }

    /// Wetterabruf starten (einmal beim Start).
    pub(super) fn start_weather(&mut self) {
        if self.sensors.tx.is_none() {
            self.sensors.tx = Some(weather::start(self.weather_config()));
        }
    }

    fn send_weather_config(&self) {
        if let Some(tx) = &self.sensors.tx {
            let _ = tx.send(self.weather_config());
        }
    }

    pub(super) fn push_sensors(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<St>();
        // Noch nicht geprüft: Prüfung anstoßen und solange „wird gesucht“ zeigen, statt kurz
        // „nicht installiert“ aufblitzen zu lassen.
        let Some(driver) = self.sensors.driver else {
            g.set_cpu_driver(t("set.cpu_driver.checking").into());
            g.set_cpu_driver_checking(true);
            g.set_cpu_driver_ok(false);
            g.set_cpu_driver_busy(false);
            self.check_driver();
            return self.push_weather();
        };
        g.set_cpu_driver_checking(false);
        let key = match driver {
            CpuDriver::Missing => "set.cpu_driver.missing",
            CpuDriver::NeedsAdmin => "set.cpu_driver.admin",
            CpuDriver::Unsupported => "set.cpu_driver.unsupported",
            CpuDriver::Ready => "set.cpu_driver.ready",
        };
        let key = if self.sensors.installing {
            "set.cpu_driver.installing"
        } else {
            key
        };
        g.set_cpu_driver(t(key).into());
        g.set_cpu_driver_local(pawnio_setup().is_some());
        g.set_cpu_driver_busy(self.sensors.installing);
        g.set_cpu_driver_ok(driver == CpuDriver::Ready);
        self.push_weather();
    }

    /// PawnIO suchen (im Hintergrund, mindestens kurz sichtbar).
    fn check_driver(&mut self) {
        if self.sensors.checking {
            return;
        }
        self.sensors.checking = true;
        std::thread::spawn(|| {
            let t0 = std::time::Instant::now();
            let d = de_sensors::cpu_driver();
            if let Some(rest) = std::time::Duration::from_millis(700).checked_sub(t0.elapsed()) {
                std::thread::sleep(rest);
            }
            post(move |a| {
                a.sensors.checking = false;
                a.sensors.driver = Some(d);
                a.push_sensors();
            });
        });
    }

    /// Seite „Sensoren“ geöffnet: Treiber neu suchen (man sieht, dass geprüft wird).
    fn sensors_opened(&mut self) {
        if !self.sensors.installing {
            self.sensors.driver = None;
        }
        self.push_sensors();
    }

    fn push_weather(&mut self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<St>();
        g.set_weather_mode(mode_index(self.settings.weather_mode));
        g.set_weather_place(
            self.settings
                .weather_place
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default()
                .into(),
        );
        let state = match (&self.sensors.message, weather::state()) {
            (Some(m), _) => m.clone(),
            (None, weather::State::Idle) => t("set.weather.idle"),
            (None, weather::State::Off) => t("set.weather.off"),
            (None, weather::State::NoPlace) => t("set.weather.no_place"),
            (None, weather::State::Ok { place, temp }) => tf(
                "set.weather.ok",
                &[("0", &place), ("1", &format!("{temp:.0}"))],
            ),
            (None, weather::State::Failed(e)) => tf("set.weather.failed", &[("0", &e)]),
        };
        let state = if self.settings.weather_mode == WeatherMode::Off {
            t("set.weather.off")
        } else {
            state
        };
        g.set_weather_state(state.into());
        g.set_weather_busy(self.sensors.busy);
        let names: Vec<SharedString> = self
            .sensors
            .results
            .iter()
            .map(|p| p.name.clone().into())
            .collect();
        g.set_weather_results(ModelRc::new(VecModel::from(names)));
        self.push_map();
    }

    /// PawnIO installieren: mit dem mitgelieferten Setup (sichtbar, damit man sieht, was
    /// passiert), sonst die Webseite öffnen.
    fn install_pawnio(&mut self) {
        let Some(setup) = pawnio_setup() else {
            help::open_external("https://pawnio.eu/");
            return;
        };
        if self.sensors.installing {
            return;
        }
        self.sensors.installing = true;
        std::thread::spawn(move || {
            let r = std::process::Command::new(&setup).arg("-install").status();
            post(move |a| {
                a.sensors.installing = false;
                // Neu prüfen; die Sensoren versuchen es innerhalb einer Minute selbst.
                a.sensors.driver = None;
                if let Ok(s) = r
                    && !matches!(s.code(), Some(0) | Some(3010))
                {
                    a.show_toast(tf(
                        "set.cpu_driver.install_failed",
                        &[("0", &s.code().unwrap_or(-1).to_string())],
                    ));
                }
                a.push_sensors();
            });
        });
        self.push_sensors();
    }

    fn weather_mode_changed(&mut self, i: i32) {
        self.settings.weather_mode = match i {
            1 => WeatherMode::Manual,
            2 => WeatherMode::Off,
            _ => WeatherMode::Auto,
        };
        self.sensors.message = None;
        self.schedule_save();
        self.send_weather_config();
        self.push_sensors();
    }

    fn weather_search(&mut self) {
        let Some(w) = &self.window else { return };
        let q = w.global::<St>().get_weather_query().to_string();
        if q.trim().chars().count() < 2 || self.sensors.busy {
            return;
        }
        self.sensors.busy = true;
        self.sensors.message = None;
        let german = self.settings.language == Language::De;
        std::thread::spawn(move || {
            let r = weather::search(&q, german);
            post(move |a| {
                a.sensors.busy = false;
                match r {
                    Ok(list) => {
                        if list.is_empty() {
                            a.sensors.message = Some(t("set.weather.none_found"));
                        }
                        a.sensors.results = list;
                    }
                    Err(e) => {
                        a.sensors.results.clear();
                        a.sensors.message = Some(tf("set.weather.failed", &[("0", &e)]));
                    }
                }
                a.push_sensors();
            });
        });
        self.push_sensors();
    }

    fn weather_pick(&mut self, i: i32) {
        let Some(p) = self.sensors.results.get(i.max(0) as usize).cloned() else {
            return;
        };
        self.map_center_on(p.lat, p.lon, 11);
        self.set_weather_place(p);
    }

    /// Ort übernehmen (Suche, Karte, eigener Standort). Ein gewählter Ort gilt dann auch:
    /// Modus „nur eingegebener Ort“.
    fn set_weather_place(&mut self, p: WeatherPlace) {
        self.settings.weather_place = Some(p);
        self.settings.weather_mode = WeatherMode::Manual;
        self.sensors.results.clear();
        self.sensors.message = None;
        if let Some(w) = &self.window {
            w.global::<St>().set_weather_query(SharedString::new());
        }
        self.schedule_save();
        self.send_weather_config();
        self.push_sensors();
    }
}

impl App {
    /// Beim Tippen suchen, aber erst, wenn kurz nichts mehr kommt.
    fn weather_typed(&mut self) {
        self.sensors.typed += 1;
        let n = self.sensors.typed;
        slint::Timer::single_shot(std::time::Duration::from_millis(400), move || {
            with_app(|a| {
                if a.sensors.typed == n {
                    a.weather_search();
                }
            });
        });
    }

    /// Standort von Windows übernehmen (wenn erlaubt), mit Ortsname.
    fn weather_locate(&mut self) {
        if self.sensors.locating {
            return;
        }
        self.sensors.locating = true;
        let german = self.settings.language == Language::De;
        std::thread::spawn(move || {
            let r = weather::locate().map(|(lat, lon)| {
                let name = weather::reverse(lat, lon, german)
                    .unwrap_or_else(|_| format!("{lat:.3}, {lon:.3}"));
                WeatherPlace { name, lat, lon }
            });
            post(move |a| {
                a.sensors.locating = false;
                match r {
                    Some(p) => {
                        a.map_center_on(p.lat, p.lon, 11);
                        a.set_weather_place(p);
                    }
                    None => {
                        a.sensors.message = Some(t("set.weather.no_location"));
                        a.push_sensors();
                    }
                }
            });
        });
        self.push_sensors();
    }

    // ------------------------------------------------------------ Karte

    fn map_center_on(&mut self, lat: f64, lon: f64, zoom: u8) {
        let m = &mut self.sensors.map;
        m.zoom = zoom.clamp(2, 17);
        m.center = weather::to_px(lat, lon, m.zoom);
        m.ready = true;
        self.push_map();
    }

    fn map_size(&mut self, w: f32, h: f32) {
        self.sensors.map.size = (f64::from(w.max(50.0)), f64::from(h.max(50.0)));
        if !self.sensors.map.ready {
            self.sensors.map.ready = true;
            if let Some(p) = self.settings.weather_place.clone() {
                let m = &mut self.sensors.map;
                m.zoom = 10;
                m.center = weather::to_px(p.lat, p.lon, 10);
            }
        }
        self.push_map();
    }

    fn map_drag_start(&mut self) {
        self.sensors.map.drag_from = Some(self.sensors.map.center);
        self.sensors.map.dragged = 0.0;
    }

    fn map_drag(&mut self, dx: f32, dy: f32) {
        let m = &mut self.sensors.map;
        let Some(from) = m.drag_from else { return };
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        m.dragged = m.dragged.max(dx.hypot(dy));
        let n = 256.0 * f64::from(1u32 << m.zoom);
        m.center = ((from.0 - dx).rem_euclid(n), (from.1 - dy).clamp(0.0, n));
        self.push_map();
    }

    /// Klick (nicht nach dem Ziehen): Ort dort wählen, Name kommt nach.
    fn map_click(&mut self, x: f32, y: f32) {
        let m = &self.sensors.map;
        if m.dragged > 4.0 {
            return;
        }
        let left = m.center.0 - m.size.0 / 2.0;
        let top = m.center.1 - m.size.1 / 2.0;
        let (lat, lon) = weather::from_px(left + f64::from(x), top + f64::from(y), m.zoom);
        let coords = format!("{lat:.3}, {lon:.3}");
        self.set_weather_place(WeatherPlace {
            name: coords.clone(),
            lat,
            lon,
        });
        let german = self.settings.language == Language::De;
        std::thread::spawn(move || {
            let name = weather::reverse(lat, lon, german);
            post(move |a| {
                // Nur, wenn inzwischen kein anderer Ort gewählt wurde.
                if let (Ok(name), Some(p)) = (name, a.settings.weather_place.clone())
                    && p.name == coords
                {
                    a.set_weather_place(WeatherPlace { name, ..p });
                }
            });
        });
    }

    /// Zoomen um einen Punkt im Kartenfeld (der Punkt bleibt unter der Maus).
    fn map_zoom(&mut self, dir: i32, x: f32, y: f32) {
        let m = &mut self.sensors.map;
        let z = (i32::from(m.zoom) + dir.signum()).clamp(2, 17) as u8;
        if z == m.zoom {
            return;
        }
        let (x, y) = (f64::from(x), f64::from(y));
        let left = m.center.0 - m.size.0 / 2.0;
        let top = m.center.1 - m.size.1 / 2.0;
        let (lat, lon) = weather::from_px(left + x, top + y, m.zoom);
        let (px, py) = weather::to_px(lat, lon, z);
        m.zoom = z;
        m.center = (px - x + m.size.0 / 2.0, py - y + m.size.1 / 2.0);
        self.push_map();
    }

    /// Sichtbare Kacheln und Markierung zeigen, fehlende laden.
    fn push_map(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<St>();
        let m = &mut self.sensors.map;
        let z = m.zoom;
        let count = 1u32 << z;
        let left = m.center.0 - m.size.0 / 2.0;
        let top = m.center.1 - m.size.1 / 2.0;
        let (tx0, ty0) = ((left / 256.0).floor() as i64, (top / 256.0).floor() as i64);
        let (tx1, ty1) = (
            ((left + m.size.0) / 256.0).floor() as i64,
            ((top + m.size.1) / 256.0).floor() as i64,
        );
        let mut shown = Vec::new();
        let mut want = Vec::new();
        for ty in ty0..=ty1 {
            if ty < 0 || ty >= i64::from(count) {
                continue;
            }
            for tx in tx0..=tx1 {
                let key = (z, tx.rem_euclid(i64::from(count)) as u32, ty as u32);
                match m.tiles.get(&key) {
                    Some(img) => shown.push(MapTile {
                        img: img.clone(),
                        x: (tx as f64 * 256.0 - left) as f32,
                        y: (ty as f64 * 256.0 - top) as f32,
                    }),
                    None if !m.loading.contains(&key) && !m.failed.contains(&key) => want.push(key),
                    None => {}
                }
            }
        }
        // Speicher begrenzen: bei Überlauf alles außer dem Sichtbaren vergessen.
        if m.tiles.len() > MAP_CACHE {
            let keep: HashSet<TileKey> = (ty0..=ty1)
                .flat_map(|ty| (tx0..=tx1).map(move |tx| (tx, ty)))
                .filter(|(_, ty)| *ty >= 0 && *ty < i64::from(count))
                .map(|(tx, ty)| (z, tx.rem_euclid(i64::from(count)) as u32, ty as u32))
                .collect();
            m.tiles.retain(|k, _| keep.contains(k));
        }
        for key in want {
            if m.loading.len() >= MAP_PARALLEL {
                break;
            }
            m.loading.insert(key);
            std::thread::spawn(move || {
                let url = format!(
                    "https://tile.openstreetmap.org/{}/{}/{}.png",
                    key.0, key.1, key.2
                );
                let buf = de_ui::store::get(&url, 512 * 1024).ok().and_then(|b| {
                    let img = image::load_from_memory(&b).ok()?.to_rgba8();
                    Some(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                        img.as_raw(),
                        img.width(),
                        img.height(),
                    ))
                });
                post(move |a| {
                    let m = &mut a.sensors.map;
                    m.loading.remove(&key);
                    match buf {
                        Some(b) => {
                            m.tiles.insert(key, Image::from_rgba8(b));
                        }
                        None => {
                            m.failed.insert(key);
                        }
                    }
                    a.push_map();
                });
            });
        }
        let marker = self.settings.weather_place.as_ref().map(|p| {
            let (px, py) = weather::to_px(p.lat, p.lon, z);
            let n = 256.0 * f64::from(count);
            // Nächste Kopie der Welt (beim Ziehen über die Datumsgrenze)
            let px = px + ((left + m.size.0 / 2.0 - px) / n).round() * n;
            ((px - left) as f32, (py - top) as f32)
        });
        g.set_map_tiles(ModelRc::new(VecModel::from(shown)));
        g.set_map_marker(marker.is_some());
        if let Some((x, y)) = marker {
            g.set_map_mx(x);
            g.set_map_my(y);
        }
        g.set_weather_locating(self.sensors.locating);
    }
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<St>();
    g.on_weather_typed(|| {
        with_app(|a| a.weather_typed());
    });
    g.on_weather_locate(|| {
        with_app(|a| a.weather_locate());
    });
    g.on_map_size(|w, h| {
        with_app(|a| a.map_size(w, h));
    });
    g.on_map_drag_start(|| {
        with_app(|a| a.map_drag_start());
    });
    g.on_map_drag(|x, y| {
        with_app(|a| a.map_drag(x, y));
    });
    g.on_map_click(|x, y| {
        with_app(|a| a.map_click(x, y));
    });
    g.on_map_zoom(|d, x, y| {
        with_app(|a| a.map_zoom(d, x, y));
    });
    g.on_weather_mode_changed(|i| {
        with_app(|a| a.weather_mode_changed(i));
    });
    g.on_weather_search(|| {
        with_app(|a| a.weather_search());
    });
    g.on_weather_pick(|i| {
        with_app(|a| a.weather_pick(i));
    });
    g.on_install_pawnio(|| {
        with_app(|a| a.install_pawnio());
    });
    g.on_sensors_refresh(|| {
        with_app(|a| a.push_sensors());
    });
    g.on_sensors_opened(|| {
        with_app(|a| a.sensors_opened());
    });
}
