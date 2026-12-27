// SPDX-License-Identifier: GPL-3.0-or-later
//! Echte Displays finden, Zustimmung prüfen, verbinden.

use crate::errors::{AppError, AppResult};
use de_core::consent::Consent;
use de_core::paths;
use de_devices::catalog::Family;
use de_devices::catalog::{Catalog, Status};
use de_devices::procs;
use de_devices::turzx::TurzxDisplay;
use de_devices::usb::{Found, UsbTransport, discover};

pub type RealDisplay = TurzxDisplay<UsbTransport>;

pub fn list() -> AppResult<Vec<Found>> {
    discover(&Catalog::builtin())
        .map_err(|e| AppError::Runtime(format!("USB-Geräte lassen sich nicht auflisten: {e}")))
}

/// Wählt ein Gerät: `auto` = das einzige passende, sonst Seriennummer oder `vid:pid`.
pub fn select(key: &str) -> AppResult<Found> {
    let all = list()?;
    let known: Vec<&Found> = all.iter().filter(|f| f.model.is_some()).collect();
    let chosen = if key.eq_ignore_ascii_case("auto") {
        match known.as_slice() {
            [one] => (*one).clone(),
            [] => {
                return Err(AppError::Runtime(
                    "Kein unterstütztes Display gefunden. Ist es eingesteckt? `de devices` zeigt, was erkannt wird.".into(),
                ));
            }
            many => {
                let keys: Vec<String> = many.iter().map(|f| f.key()).collect();
                return Err(AppError::Usage(format!(
                    "Mehrere Displays gefunden. Bitte mit --device eines wählen: {}",
                    keys.join(", ")
                )));
            }
        }
    } else {
        all.iter()
            .find(|f| f.key().eq_ignore_ascii_case(key))
            .cloned()
            .ok_or_else(|| AppError::Runtime(format!("Display „{key}“ ist nicht angeschlossen.")))?
    };
    if chosen.model.is_none() {
        return Err(AppError::Runtime(format!(
            "Gerät {:04X}:{:04X} ist nicht im Katalog. Display Engine sendet nichts an unbekannte Geräte.",
            chosen.vid, chosen.pid
        )));
    }
    Ok(chosen)
}

/// Prüft die Zustimmung bei ungeprüften Modellen. `allow` speichert sie dauerhaft.
pub fn check_consent(f: &Found, allow: bool) -> AppResult<()> {
    let model = f.model.as_ref().expect("von select geprüft");
    if model.status != Status::Ungeprueft {
        return Ok(());
    }
    let dir = paths::config_dir()
        .ok_or_else(|| AppError::Runtime("Kein Einstellungsordner (APPDATA) gefunden.".into()))?;
    let mut consent = Consent::load(&dir).value;
    if consent.has(&f.key()) {
        return Ok(());
    }
    if allow {
        consent
            .grant(&dir, &f.key())
            .map_err(|e| AppError::Runtime(format!("Zustimmung nicht speicherbar: {e}")))?;
        eprintln!("Zustimmung für {} ({}) gespeichert.", model.name, f.key());
        return Ok(());
    }
    Err(AppError::Usage(format!(
        "{} {} ist ungeprüft: niemand hat es bisher mit Display Engine getestet. Display Engine sendet nur Bild- und Helligkeitsbefehle, trotzdem ist ein Fehlverhalten nicht ausgeschlossen. Wenn du das in Kauf nimmst, wiederhole den Befehl mit --allow-unverified.",
        model.vendor, model.name
    )))
}

pub fn connect(f: &Found) -> AppResult<RealDisplay> {
    let model = f.model.clone().expect("von select geprüft");
    // Nur das TURZX-Protokoll: anderen Geräten darf die Begrüßung nicht geschickt werden.
    if model.family != Family::TurzxUsb {
        return Err(AppError::Runtime(format!(
            "{} {} lässt sich nur in der App benutzen.",
            model.vendor, model.name
        )));
    }
    let t = UsbTransport::open(f).map_err(|e| {
        let apps = procs::vendor_apps_running();
        let hint = if apps.is_empty() {
            String::new()
        } else {
            format!(" Gerade läuft: {}.", apps.join(", "))
        };
        AppError::Runtime(format!("{e}{hint}"))
    })?;
    TurzxDisplay::connect(t, model).map_err(|e| AppError::Runtime(e.to_string()))
}
