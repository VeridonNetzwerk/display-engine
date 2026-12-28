// SPDX-License-Identifier: GPL-3.0-or-later
//! Current weather as sensor values and text. It is fetched by the app (Open-Meteo, see
//! `de-ui/src/weather.rs`); this only holds the latest state.
//!
//! Sensors: `weather.temp`, `weather.feels` (°C), `weather.humidity` (%), `weather.wind` (km/h).
//! Texts for text layers: `{weather.text}` ("Sunny 20° northeast wind"),
//! `{weather.condition}`, `{weather.place}`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Weather at a location at a point in time.
#[derive(Debug, Clone, PartialEq)]
pub struct Current {
    /// Display name of the location (e.g. "Berlin").
    pub place: String,
    pub temp: f64,
    pub feels: f64,
    pub humidity: f64,
    /// km/h
    pub wind: f64,
    /// Where the wind comes from, in degrees (0 = north).
    pub wind_dir: f64,
    /// WMO weather code.
    pub code: u8,
}

static NOW: Mutex<Option<Current>> = Mutex::new(None);
/// When a theme last needed weather (seconds since 1970).
static WANTED: AtomicU64 = AtomicU64::new(0);

fn secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Set a new state (`None`: no weather, e.g. location unknown).
pub fn set(w: Option<Current>) {
    if let Ok(mut g) = NOW.lock() {
        *g = w;
    }
}

pub fn get() -> Option<Current> {
    NOW.lock().ok()?.clone()
}

/// Records that weather is currently being shown.
pub fn mark_wanted() {
    WANTED.store(secs(), Ordering::Relaxed);
}

/// Was weather needed within the last `within` seconds?
pub fn wanted_within(within: u64) -> bool {
    let t = WANTED.load(Ordering::Relaxed);
    t > 0 && secs().saturating_sub(t) <= within
}

/// Values for the sensor hub.
pub(crate) fn values(out: &mut crate::Readings) {
    mark_wanted();
    if let Some(w) = get() {
        // Omit missing values (NaN) instead of displaying "NaN".
        for (k, v) in [
            ("weather.temp", w.temp),
            ("weather.feels", w.feels),
            ("weather.humidity", w.humidity),
            ("weather.wind", w.wind),
        ] {
            if v.is_finite() {
                out.insert(k.into(), v);
            }
        }
    }
}

/// Text for `{weather.text}`, `{weather.condition}`, `{weather.place}`.
pub fn text(key: &str, de: bool) -> Option<String> {
    mark_wanted();
    let w = get()?;
    Some(match key {
        "weather.condition" => condition(w.code, de).to_string(),
        "weather.place" => w.place,
        "weather.text" => format!(
            "{} {:.0}° {}",
            condition(w.code, de),
            w.temp,
            wind_name(w.wind_dir, de)
        ),
        _ => return None,
    })
}

/// WMO weather code in words (list per the Open-Meteo documentation).
pub fn condition(code: u8, de: bool) -> &'static str {
    let (d, e) = match code {
        0 => ("Klar", "Clear"),
        1 => ("Überwiegend klar", "Mainly clear"),
        2 => ("Teilweise bewölkt", "Partly cloudy"),
        3 => ("Bedeckt", "Overcast"),
        45 | 48 => ("Nebel", "Fog"),
        51 | 53 | 55 => ("Nieselregen", "Drizzle"),
        56 | 57 => ("Gefrierender Niesel", "Freezing drizzle"),
        61 | 63 => ("Regen", "Rain"),
        65 => ("Starker Regen", "Heavy rain"),
        66 | 67 => ("Gefrierender Regen", "Freezing rain"),
        71 | 73 => ("Schnee", "Snow"),
        75 => ("Starker Schnee", "Heavy snow"),
        77 => ("Schneegriesel", "Snow grains"),
        80 | 81 => ("Regenschauer", "Rain showers"),
        82 => ("Heftige Schauer", "Violent showers"),
        85 | 86 => ("Schneeschauer", "Snow showers"),
        95 => ("Gewitter", "Thunderstorm"),
        96 | 99 => ("Gewitter mit Hagel", "Thunderstorm with hail"),
        _ => ("–", "–"),
    };
    if de { d } else { e }
}

/// Wind direction (where it comes from) as a word, eight directions.
pub fn wind_name(deg: f64, de: bool) -> &'static str {
    const DE: [&str; 8] = [
        "Nordwind",
        "Nordostwind",
        "Ostwind",
        "Südostwind",
        "Südwind",
        "Südwestwind",
        "Westwind",
        "Nordwestwind",
    ];
    const EN: [&str; 8] = [
        "N wind", "NE wind", "E wind", "SE wind", "S wind", "SW wind", "W wind", "NW wind",
    ];
    let i = ((deg.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8;
    if de { DE[i] } else { EN[i] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_directions() {
        assert_eq!(wind_name(0.0, true), "Nordwind");
        assert_eq!(wind_name(44.0, true), "Nordostwind");
        assert_eq!(wind_name(350.0, true), "Nordwind");
        assert_eq!(wind_name(225.0, false), "SW wind");
    }

    #[test]
    fn text_and_values() {
        set(Some(Current {
            place: "Berlin".into(),
            temp: 20.4,
            feels: 19.0,
            humidity: 60.0,
            wind: 12.0,
            wind_dir: 45.0,
            code: 2,
        }));
        assert_eq!(
            text("weather.text", true).as_deref(),
            Some("Teilweise bewölkt 20° Nordostwind")
        );
        assert_eq!(text("weather.place", true).as_deref(), Some("Berlin"));
        let mut r = crate::Readings::new();
        values(&mut r);
        assert_eq!(r.get("weather.temp"), Some(&20.4));
        assert!(wanted_within(5));
        set(None);
    }
}
