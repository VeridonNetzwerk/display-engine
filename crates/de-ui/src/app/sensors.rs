// SPDX-License-Identifier: GPL-3.0-or-later
//! Einstellungsseite „Sensoren“: Zustand des PawnIO-Treibers, Ort für das Wetter.

use super::*;
use crate::St;
use de_core::settings::{WeatherMode, WeatherPlace};
use de_sensors::CpuDriver;
use de_ui::weather::{self, Config};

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
        self.settings.weather_place = Some(p);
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

pub fn wire(w: &AppWindow) {
    let g = w.global::<St>();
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
