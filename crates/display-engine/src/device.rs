// SPDX-License-Identifier: GPL-3.0-or-later
//! Find real displays, check consent, connect.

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
        .map_err(|e| AppError::Runtime(format!("USB devices cannot be listed: {e}")))
}

/// Selects a device: `auto` = the only matching one, otherwise serial number or `vid:pid`.
pub fn select(key: &str) -> AppResult<Found> {
    let all = list()?;
    let known: Vec<&Found> = all.iter().filter(|f| f.model.is_some()).collect();
    let chosen = if key.eq_ignore_ascii_case("auto") {
        match known.as_slice() {
            [one] => (*one).clone(),
            [] => {
                return Err(AppError::Runtime(
                    "No supported display found. Is it plugged in? `de devices` shows what is detected.".into(),
                ));
            }
            many => {
                let keys: Vec<String> = many.iter().map(|f| f.key()).collect();
                return Err(AppError::Usage(format!(
                    "Multiple displays found. Please choose one with --device: {}",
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
            "Device {:04X}:{:04X} is not in the catalog. Display Engine sends nothing to unknown devices.",
            chosen.vid, chosen.pid
        )));
    }
    Ok(chosen)
}

/// Checks consent for unverified models. `allow` stores it permanently.
pub fn check_consent(f: &Found, allow: bool) -> AppResult<()> {
    let model = f.model.as_ref().expect("checked by select");
    if model.status != Status::Ungeprueft {
        return Ok(());
    }
    let dir = paths::config_dir()
        .ok_or_else(|| AppError::Runtime("No settings directory (APPDATA) found.".into()))?;
    let mut consent = Consent::load(&dir).value;
    if consent.has(&f.key()) {
        return Ok(());
    }
    if allow {
        consent
            .grant(&dir, &f.key())
            .map_err(|e| AppError::Runtime(format!("Consent not saveable: {e}")))?;
        eprintln!("Consent for {} ({}) saved.", model.name, f.key());
        return Ok(());
    }
    Err(AppError::Usage(format!(
        "{} {} is unverified: nobody has tested it with Display Engine so far. Display Engine only sends image and brightness commands, yet misbehavior cannot be ruled out. If you accept that, repeat the command with --allow-unverified.",
        model.vendor, model.name
    )))
}

pub fn connect(f: &Found) -> AppResult<RealDisplay> {
    let model = f.model.clone().expect("checked by select");
    // Only the TURZX protocol: the greeting must not be sent to other devices.
    if model.family != Family::TurzxUsb {
        return Err(AppError::Runtime(format!(
            "{} {} can only be used in the app.",
            model.vendor, model.name
        )));
    }
    let t = UsbTransport::open(f).map_err(|e| {
        let apps = procs::vendor_apps_running();
        let hint = if apps.is_empty() {
            String::new()
        } else {
            format!(" Currently active: {}.", apps.join(", "))
        };
        AppError::Runtime(format!("{e}{hint}"))
    })?;
    TurzxDisplay::connect(t, model).map_err(|e| AppError::Runtime(e.to_string()))
}
