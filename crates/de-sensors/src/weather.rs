// SPDX-License-Identifier: GPL-3.0-or-later
//! Aktuelles Wetter als Sensorwerte und Text. Abgerufen wird es von der App (Open-Meteo,
//! siehe `de-ui/src/weather.rs`); hier liegt nur der letzte Stand.
//!
//! Sensoren: `weather.temp`, `weather.feels` (°C), `weather.humidity` (%), `weather.wind`
//! (km/h). Texte für Text-Ebenen: `{weather.text}` („Sonnig 20° Nordostwind“),
//! `{weather.condition}`, `{weather.place}`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Wetter an einem Ort zu einem Zeitpunkt.
#[derive(Debug, Clone, PartialEq)]
pub struct Current {
    /// Anzeigename des Orts (z. B. „Berlin“).
    pub place: String,
    pub temp: f64,
    pub feels: f64,
    pub humidity: f64,
    /// km/h
    pub wind: f64,
    /// Woher der Wind kommt, in Grad (0 = Nord).
    pub wind_dir: f64,
    /// WMO-Wettercode.
    pub code: u8,
}

static NOW: Mutex<Option<Current>> = Mutex::new(None);
/// Wann zuletzt ein Theme Wetter brauchte (Sekunden seit 1970).
static WANTED: AtomicU64 = AtomicU64::new(0);

fn secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Neuen Stand setzen (`None`: kein Wetter, z. B. Ort unbekannt).
pub fn set(w: Option<Current>) {
    if let Ok(mut g) = NOW.lock() {
        *g = w;
    }
}

pub fn get() -> Option<Current> {
    NOW.lock().ok()?.clone()
}

/// Merkt sich, dass gerade Wetter gezeigt wird.
pub fn mark_wanted() {
    WANTED.store(secs(), Ordering::Relaxed);
}

/// Wurde Wetter in den letzten `within` Sekunden gebraucht?
pub fn wanted_within(within: u64) -> bool {
    let t = WANTED.load(Ordering::Relaxed);
    t > 0 && secs().saturating_sub(t) <= within
}

/// Werte für den Sensor-Hub.
pub(crate) fn values(out: &mut crate::Readings) {
    mark_wanted();
    if let Some(w) = get() {
        // Fehlende Angaben (NaN) weglassen, statt „NaN“ anzuzeigen.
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

/// Text für `{weather.text}`, `{weather.condition}`, `{weather.place}`.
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

/// WMO-Wettercode in Worten (Liste laut Open-Meteo-Dokumentation).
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

/// Windrichtung (woher) als Wort, acht Richtungen.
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
