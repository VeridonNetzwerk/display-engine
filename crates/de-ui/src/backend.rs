// SPDX-License-Identifier: GPL-3.0-or-later
//! Echte Hardware für die Engine: USB-Geräte aus dem Katalog plus virtuelle Displays.

use crate::engine::{Backend, DeviceInfo, OpenError, Opened};
use de_devices::catalog::{Catalog, Family, Model};
use de_devices::hid::{HidDisplay, HidTransport};
use de_devices::serial_displays::{self, SerialFound};
use de_devices::thermalright::ThermalrightBulk;
use de_devices::turzx::TurzxDisplay;
use de_devices::usb::{Found, OpenError as UsbOpenError, UsbTransport, discover};
use de_devices::virtual_display::VirtualDisplay;
use std::collections::HashMap;

pub const VIRTUAL_PREFIX: &str = "virtual:";

/// Kennungen der virtuellen Displays: `virtual:<modell>`, weitere gleichen Modells
/// `virtual:<modell>#2`, `#3` … So behält jedes seine Einstellungen.
pub fn virtual_keys(models: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (i, m) in models.iter().enumerate() {
        let n = models[..i].iter().filter(|x| *x == m).count() + 1;
        let key = if n == 1 {
            format!("{VIRTUAL_PREFIX}{m}")
        } else {
            format!("{VIRTUAL_PREFIX}{m}#{n}")
        };
        out.push((key, m.clone()));
    }
    out
}

pub struct UsbBackend {
    catalog: Catalog,
    virtual_models: Vec<String>,
    found: Vec<Found>,
    serial: Vec<SerialFound>,
    /// Rev.-C-Displays, die dieses Programm aufgeweckt hat: neuer Port → alte Kennung und
    /// Modell. Nach dem Aufwecken melden sie sich alle gleich, die Größe kennt nur der Katalog.
    woken: HashMap<String, (String, Model)>,
    /// `false`: nur das virtuelle Display (zum Ausprobieren, kein USB-Zugriff).
    usb: bool,
}

impl UsbBackend {
    pub fn new(virtual_models: Vec<String>, usb: bool) -> Self {
        Self {
            catalog: Catalog::builtin(),
            virtual_models,
            found: Vec::new(),
            serial: Vec::new(),
            woken: HashMap::new(),
            usb,
        }
    }
}

impl UsbBackend {
    #[cfg(windows)]
    fn open_serial(&mut self, info: &DeviceInfo, model: Model) -> Result<Opened, OpenError> {
        let found = self
            .serial
            .iter()
            .find(|s| match self.woken.get(&s.port.name) {
                Some((k, _)) => *k == info.key,
                None => s.key() == info.key,
            })
            .cloned()
            .ok_or_else(|| OpenError::Other("nicht mehr angeschlossen".into()))?;
        let found = SerialFound {
            model: Some(model.clone()),
            ..found
        };
        let (d, port) = serial_displays::open(&found).map_err(|e| {
            let text = e.to_string();
            // „Busy“ nur, wenn der Port belegt war – dann hilft das Beenden anderer Programme.
            if text.contains("lässt sich nicht öffnen") {
                OpenError::Busy(text)
            } else {
                OpenError::Other(text)
            }
        })?;
        if port != found.port.name {
            self.woken.insert(port, (info.key.clone(), model));
        }
        let firmware = d.firmware().map(str::to_string);
        Ok(Opened {
            display: Box::new(d),
            firmware,
        })
    }

    #[cfg(not(windows))]
    fn open_serial(&mut self, _info: &DeviceInfo, _model: Model) -> Result<Opened, OpenError> {
        Err(OpenError::Other(
            "serielle Displays nur unter Windows".into(),
        ))
    }
}

impl Backend for UsbBackend {
    fn scan(&mut self) -> Vec<DeviceInfo> {
        // Ein Fehler beim Auflisten heißt hier nur: gerade keine Geräte sichtbar.
        self.found = if self.usb {
            discover(&self.catalog).unwrap_or_default()
        } else {
            Vec::new()
        };
        self.serial = if self.usb {
            serial_displays::discover(&self.catalog)
        } else {
            Vec::new()
        };
        for s in &mut self.serial {
            if let Some((_, m)) = self.woken.get(&s.port.name) {
                s.model = Some(m.clone());
            }
        }
        let mut out: Vec<DeviceInfo> = self
            .found
            .iter()
            .map(|f| DeviceInfo {
                key: f.key(),
                model: f.model.clone(),
                product: f.product.clone(),
                usb_id: Some((f.vid, f.pid)),
                is_virtual: false,
            })
            .collect();
        for s in &self.serial {
            let key = match self.woken.get(&s.port.name) {
                Some((k, _)) => k.clone(),
                None => s.key(),
            };
            out.push(DeviceInfo {
                key,
                model: s.model.clone(),
                product: Some(s.port.name.clone()),
                usb_id: Some((s.port.vid, s.port.pid)),
                is_virtual: false,
            });
        }
        for (key, id) in virtual_keys(&self.virtual_models) {
            if let Some(m) = self.catalog.find(&id) {
                out.push(DeviceInfo {
                    key,
                    model: Some(m.clone()),
                    product: None,
                    usb_id: None,
                    is_virtual: true,
                });
            }
        }
        out
    }

    fn set_virtual(&mut self, models: Vec<String>) {
        self.virtual_models = models;
    }

    fn open(&mut self, info: &DeviceInfo) -> Result<Opened, OpenError> {
        let model = info
            .model
            .clone()
            .ok_or_else(|| OpenError::Other("nicht im Katalog".into()))?;
        if info.is_virtual {
            return Ok(Opened {
                display: Box::new(VirtualDisplay::new(model)),
                firmware: None,
            });
        }
        if model.family.is_serial() {
            return self.open_serial(info, model);
        }
        let found = self
            .found
            .iter()
            .find(|f| f.key() == info.key)
            .ok_or_else(|| OpenError::Other("nicht mehr angeschlossen".into()))?;
        if model.family.is_hid() {
            let t = HidTransport::open(found.vid, found.pid, found.serial.as_deref())
                .map_err(|e| OpenError::Busy(e.to_string()))?;
            let d = HidDisplay::connect(t, model).map_err(|e| OpenError::Other(e.to_string()))?;
            return Ok(Opened {
                display: Box::new(d),
                firmware: None,
            });
        }
        let t = UsbTransport::open(found).map_err(|e| match e {
            UsbOpenError::Busy(d) => OpenError::Busy(d),
            other => OpenError::Other(other.to_string()),
        })?;
        if model.family == Family::ThermalrightBulk {
            let d =
                ThermalrightBulk::connect(t, model).map_err(|e| OpenError::Other(e.to_string()))?;
            let firmware = Some(d.firmware());
            return Ok(Opened {
                display: Box::new(d),
                firmware,
            });
        }
        let d = TurzxDisplay::connect(t, model).map_err(|e| OpenError::Other(e.to_string()))?;
        let firmware = Some(d.firmware().to_string()).filter(|s| !s.is_empty());
        Ok(Opened {
            display: Box::new(d),
            firmware,
        })
    }

    fn vendor_apps(&mut self) -> Vec<String> {
        if !self.usb {
            return Vec::new();
        }
        de_devices::procs::vendor_apps_running()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_number_duplicates() {
        let v: Vec<String> = ["a", "b", "a", "a"].iter().map(|s| s.to_string()).collect();
        let k: Vec<String> = super::virtual_keys(&v).into_iter().map(|x| x.0).collect();
        assert_eq!(k, ["virtual:a", "virtual:b", "virtual:a#2", "virtual:a#3"]);
    }
}
