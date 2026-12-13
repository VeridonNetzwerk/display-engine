// SPDX-License-Identifier: GPL-3.0-or-later
//! Wetter von Open-Meteo (<https://open-meteo.com>, Daten unter CC BY 4.0, ohne Schlüssel).
//!
//! - Abgerufen wird nur, solange ein gezeigtes Theme Wetter enthält, höchstens alle 15 Minuten.
//! - Der Ort kommt aus der Windows-Standortermittlung (wenn in Windows erlaubt) oder aus der
//!   Ortssuche (Open-Meteo Geocoding, Ortsdaten von GeoNames).
//! - Gesendet werden nur Koordinaten (auf zwei Nachkommastellen, etwa 1 km) bzw. der Suchtext.

use de_core::settings::{WeatherMode, WeatherPlace};
use de_sensors::weather::Current;
use serde_json::Value;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Wie oft das Wetter neu geholt wird.
const EVERY: Duration = Duration::from_secs(15 * 60);
/// So lange gilt ein Theme nach dem letzten Zeichnen als „zeigt Wetter“.
const WANTED_SECS: u64 = 120;

/// Einstellungen für den Abruf.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    pub mode: WeatherMode,
    pub place: Option<WeatherPlace>,
    pub german: bool,
}

/// Was zuletzt passiert ist (für die Einstellungen).
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Idle,
    Off,
    /// Kein Ort: Windows gibt keinen Standort heraus und es ist keiner eingegeben.
    NoPlace,
    Ok {
        place: String,
        temp: f64,
    },
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State {
    STATE.lock().map(|s| s.clone()).unwrap_or(State::Idle)
}

fn set_state(s: State) {
    if let Ok(mut g) = STATE.lock() {
        *g = s;
    }
}

/// Startet den Abruf-Thread. Neue Einstellungen über den zurückgegebenen Sender; jede
/// Nachricht löst sofort einen neuen Abruf aus (falls Wetter gezeigt wird).
pub fn start(cfg: Config) -> Sender<Config> {
    let (tx, rx) = channel();
    let _ = std::thread::Builder::new()
        .name("weather".into())
        .spawn(move || run(cfg, rx));
    tx
}

fn run(mut cfg: Config, rx: Receiver<Config>) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut last: Option<(Instant, Config)> = None;
    // Standort von Windows, höchstens einmal je Stunde gefragt.
    let mut located: Option<(Instant, Option<(f64, f64)>)> = None;
    loop {
        let mut changed = false;
        // Wetter aus: ohne Zeitgrenze auf eine neue Einstellung warten (kein Aufwachen).
        let next = if cfg.mode == WeatherMode::Off {
            rx.recv()
                .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(Duration::from_secs(20))
        };
        match next {
            Ok(c) => {
                cfg = c;
                while let Ok(c) = rx.try_recv() {
                    cfg = c;
                }
                changed = true;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        if cfg.mode == WeatherMode::Off {
            de_sensors::weather::set(None);
            set_state(State::Off);
            last = None;
            continue;
        }
        if !de_sensors::weather::wanted_within(WANTED_SECS) {
            continue;
        }
        let fresh = last
            .as_ref()
            .is_some_and(|(t, c)| t.elapsed() < EVERY && *c == cfg);
        if fresh && !changed {
            continue;
        }
        let place = match cfg.mode {
            WeatherMode::Manual => cfg.place.clone(),
            _ => {
                if located
                    .as_ref()
                    .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(3600))
                {
                    located = Some((Instant::now(), locate()));
                }
                match located.as_ref().and_then(|l| l.1) {
                    Some((lat, lon)) => Some(WeatherPlace {
                        name: String::new(),
                        lat,
                        lon,
                    }),
                    None => cfg.place.clone(),
                }
            }
        };
        let Some(place) = place else {
            de_sensors::weather::set(None);
            set_state(State::NoPlace);
            last = Some((Instant::now(), cfg.clone()));
            continue;
        };
        match fetch(&place) {
            Ok(w) => {
                set_state(State::Ok {
                    place: w.place.clone(),
                    temp: w.temp,
                });
                de_sensors::weather::set(Some(w));
            }
            Err(e) => set_state(State::Failed(e)),
        }
        last = Some((Instant::now(), cfg.clone()));
    }
}

/// Zahl für die Adresse, auf zwei Nachkommastellen (etwa 1 km genau).
fn coord(v: f64) -> String {
    format!("{v:.2}")
}

pub fn forecast_url(lat: f64, lon: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}\
         &current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,\
         wind_speed_10m,wind_direction_10m&timezone=auto",
        coord(lat),
        coord(lon)
    )
}

/// Aktuelles Wetter an einem Ort holen.
pub fn fetch(place: &WeatherPlace) -> Result<Current, String> {
    let body = crate::store::get(&forecast_url(place.lat, place.lon), 64 * 1024)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    parse_forecast(&v, &place.name).ok_or_else(|| "unerwartete Antwort".to_string())
}

/// Antwort der Vorhersage lesen. Ohne Ortsnamen (Windows-Standort) wird die Stadt aus der
/// Zeitzone genommen (z. B. „Europe/Berlin“ → „Berlin“).
pub fn parse_forecast(v: &Value, name: &str) -> Option<Current> {
    let c = &v["current"];
    let num = |k: &str| c[k].as_f64();
    let place = if name.is_empty() {
        v["timezone"]
            .as_str()
            .and_then(|t| t.rsplit('/').next())
            .unwrap_or("")
            .replace('_', " ")
    } else {
        // Nur der Ort, ohne Land („Berlin, Deutschland“ → „Berlin“).
        name.split(',').next().unwrap_or(name).trim().to_string()
    };
    Some(Current {
        place,
        temp: num("temperature_2m")?,
        feels: num("apparent_temperature").unwrap_or(f64::NAN),
        humidity: num("relative_humidity_2m").unwrap_or(f64::NAN),
        wind: num("wind_speed_10m").unwrap_or(0.0),
        wind_dir: num("wind_direction_10m").unwrap_or(0.0),
        code: c["weather_code"].as_u64().unwrap_or(255).min(255) as u8,
    })
}

/// Text für eine Adresse kodieren (RFC 3986, alles außer A–Z a–z 0–9 - _ . ~).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Orte zu einem Suchtext (höchstens 8).
pub fn search(query: &str, german: bool) -> Result<Vec<WeatherPlace>, String> {
    let q = query.trim();
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=8&language={}&format=json",
        encode(q),
        if german { "de" } else { "en" }
    );
    let body = crate::store::get(&url, 256 * 1024)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(parse_search(&v))
}

pub fn parse_search(v: &Value) -> Vec<WeatherPlace> {
    let Some(list) = v["results"].as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|r| {
            let name = r["name"].as_str()?;
            let mut parts = vec![name.to_string()];
            for k in ["admin1", "country"] {
                if let Some(s) = r[k].as_str()
                    && !s.is_empty()
                    && s != name
                {
                    parts.push(s.to_string());
                }
            }
            Some(WeatherPlace {
                name: parts.join(", "),
                lat: r["latitude"].as_f64()?,
                lon: r["longitude"].as_f64()?,
            })
        })
        .collect()
}

/// Ortsname zu Koordinaten (Nominatim von OpenStreetMap; eine Anfrage je Klick auf die Karte).
pub fn reverse(lat: f64, lon: f64, german: bool) -> Result<String, String> {
    let url = format!(
        "https://nominatim.openstreetmap.org/reverse?lat={lat:.4}&lon={lon:.4}&format=jsonv2&zoom=10&accept-language={}",
        if german { "de" } else { "en" }
    );
    let body = crate::store::get(&url, 128 * 1024)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    parse_reverse(&v).ok_or_else(|| "kein Ort".to_string())
}

/// „Ort, Land“ aus einer Nominatim-Antwort.
pub fn parse_reverse(v: &Value) -> Option<String> {
    let a = &v["address"];
    let place = [
        "city",
        "town",
        "village",
        "municipality",
        "hamlet",
        "suburb",
        "county",
        "state",
    ]
    .iter()
    .find_map(|k| a[*k].as_str().filter(|s| !s.is_empty()))?;
    let mut parts = vec![place.to_string()];
    if let Some(c) = a["country"]
        .as_str()
        .filter(|c| !c.is_empty() && *c != place)
    {
        parts.push(c.to_string());
    }
    Some(parts.join(", "))
}

/// Web-Mercator: Breite/Länge → Weltpixel bei Zoomstufe `z` (256er-Kacheln).
pub fn to_px(lat: f64, lon: f64, z: u8) -> (f64, f64) {
    let n = 256.0 * f64::from(1u32 << z);
    let lat = lat.clamp(-85.05, 85.05).to_radians();
    let x = (lon + 180.0) / 360.0 * n;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    (x, y)
}

/// Umkehrung von [`to_px`].
pub fn from_px(x: f64, y: f64, z: u8) -> (f64, f64) {
    let n = 256.0 * f64::from(1u32 << z);
    let lon = x / n * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y / n))
        .sinh()
        .atan()
        .to_degrees();
    (
        lat,
        lon.rem_euclid(360.0)
            - if lon.rem_euclid(360.0) > 180.0 {
                360.0
            } else {
                0.0
            },
    )
}

/// Standort von Windows (Breite, Länge). `None`, wenn die Standortdienste aus sind oder
/// Desktop-Apps keinen Zugriff haben.
#[cfg(windows)]
pub fn locate() -> Option<(f64, f64)> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    let access = Geolocator::RequestAccessAsync().ok()?.join().ok()?;
    if access != GeolocationAccessStatus::Allowed {
        return None;
    }
    // Standardgenauigkeit (grob, meist über WLAN-Netze); mehr braucht das Wetter nicht.
    let g = Geolocator::new().ok()?;
    let pos = g.GetGeopositionAsync().ok()?.join().ok()?;
    let p = pos.Coordinate().ok()?.Point().ok()?.Position().ok()?;
    Some((p.Latitude, p.Longitude))
}

#[cfg(not(windows))]
pub fn locate() -> Option<(f64, f64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forecast_is_parsed() {
        let v: Value = serde_json::from_str(
            r#"{"timezone":"Europe/Berlin","current":{"time":"2026-12-01T14:00",
            "temperature_2m":4.3,"relative_humidity_2m":81,"apparent_temperature":1.2,
            "weather_code":3,"wind_speed_10m":11.5,"wind_direction_10m":250}}"#,
        )
        .unwrap();
        let c = parse_forecast(&v, "").unwrap();
        assert_eq!(c.place, "Berlin");
        assert_eq!(c.temp, 4.3);
        assert_eq!(c.code, 3);
        let c = parse_forecast(&v, "Potsdam, Brandenburg, Deutschland").unwrap();
        assert_eq!(c.place, "Potsdam");
    }

    #[test]
    fn search_results_are_named() {
        let v: Value = serde_json::from_str(
            r#"{"results":[{"name":"Berlin","latitude":52.52,"longitude":13.41,
            "country":"Deutschland","admin1":"Berlin"},{"name":"X"}]}"#,
        )
        .unwrap();
        let p = parse_search(&v);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].name, "Berlin, Deutschland");
    }

    #[test]
    fn mercator_round_trip_and_reverse_names() {
        let (x, y) = to_px(52.52, 13.405, 10);
        let (lat, lon) = from_px(x, y, 10);
        assert!((lat - 52.52).abs() < 1e-6 && (lon - 13.405).abs() < 1e-6);
        assert_eq!(to_px(0.0, -180.0, 0), (0.0, 128.0));
        let v: Value = serde_json::from_str(
            r#"{"address":{"town":"Potsdam","state":"Brandenburg","country":"Deutschland"}}"#,
        )
        .unwrap();
        assert_eq!(parse_reverse(&v).unwrap(), "Potsdam, Deutschland");
        assert!(parse_reverse(&serde_json::json!({"error":"x"})).is_none());
    }

    #[test]
    fn urls_are_safe() {
        assert_eq!(encode("São Paulo"), "S%C3%A3o%20Paulo");
        assert!(forecast_url(52.52437, 13.41053).contains("latitude=52.52&longitude=13.41"));
    }
}
