// SPDX-License-Identifier: GPL-3.0-or-later
//! USB-Zugriff über WinUSB (nusb). `discover` liest nur den USB-Bus, sendet nichts.

use crate::catalog::{Catalog, Model};
use crate::transport::{Transport, TransportError};
use nusb::transfer::{Bulk, In, Out};
use nusb::{Endpoint, MaybeFuture};
use std::time::Duration;

const EP_OUT: u8 = 0x01;
const EP_IN: u8 = 0x81;
const READ_BUF: usize = 1024; // > 512, damit das ZLP nach einer 512-Byte-Antwort mitgelesen wird
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Ein am USB gefundenes Gerät, dessen Kennung im Katalog steht (oder die TURZX-VID hat).
#[derive(Clone)]
pub struct Found {
    pub info: nusb::DeviceInfo,
    pub model: Option<Model>,
    pub vid: u16,
    pub pid: u16,
    pub serial: Option<String>,
    pub product: Option<String>,
}

impl Found {
    /// Kurze, stabile Kennung für die Kommandozeile.
    pub fn key(&self) -> String {
        self.serial
            .clone()
            .unwrap_or_else(|| format!("{:04x}:{:04x}", self.vid, self.pid))
    }
}

const KNOWN_VIDS: [u16; 1] = [0x1CBE];

/// Listet passende USB-Geräte. Liest nur die Beschreibungen, die Windows ohnehin kennt.
pub fn discover(cat: &Catalog) -> Result<Vec<Found>, TransportError> {
    let list = nusb::list_devices()
        .wait()
        .map_err(|e| TransportError::Io(e.to_string()))?;
    let mut out = Vec::new();
    for info in list {
        let (vid, pid) = (info.vendor_id(), info.product_id());
        let model = cat
            .match_usb(vid, pid, info.serial_number())
            .filter(|m| !m.family.is_serial())
            .cloned();
        if model.is_none() && !KNOWN_VIDS.contains(&vid) {
            continue;
        }
        out.push(Found {
            serial: info.serial_number().map(str::to_string),
            product: info.product_string().map(str::to_string),
            info,
            model,
            vid,
            pid,
        });
    }
    out.sort_by_key(|f| f.key());
    Ok(out)
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(
        "Das Display lässt sich nicht öffnen ({0}). Meist benutzt es gerade ein anderes Programm, z. B. die Hersteller-App. Bitte das Programm beenden und erneut versuchen."
    )]
    Busy(String),
    #[error("Das Display hat nicht die erwartete USB-Schnittstelle: {0}")]
    Interface(String),
}

pub struct UsbTransport {
    out: Endpoint<Bulk, Out>,
    inp: Endpoint<Bulk, In>,
}

impl UsbTransport {
    pub fn open(found: &Found) -> Result<Self, OpenError> {
        let dev = found
            .info
            .open()
            .wait()
            .map_err(|e| OpenError::Busy(e.to_string()))?;
        let iface = dev
            .claim_interface(0)
            .wait()
            .map_err(|e| OpenError::Busy(e.to_string()))?;
        let out = iface
            .endpoint::<Bulk, Out>(EP_OUT)
            .map_err(|e| OpenError::Interface(e.to_string()))?;
        let inp = iface
            .endpoint::<Bulk, In>(EP_IN)
            .map_err(|e| OpenError::Interface(e.to_string()))?;
        Ok(Self { out, inp })
    }

    fn read_once(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        let buf = self.inp.allocate(READ_BUF);
        self.inp.submit(buf);
        match self.inp.wait_next_complete(timeout) {
            Some(c) => {
                c.status.map_err(|e| TransportError::Io(e.to_string()))?;
                let mut v = c.buffer.into_vec();
                v.truncate(c.actual_len);
                Ok(Some(v))
            }
            None => {
                self.inp.cancel_all();
                // Abgebrochene Übertragung abholen, damit nichts hängen bleibt.
                let _ = self.inp.wait_next_complete(Duration::from_millis(500));
                Ok(None)
            }
        }
    }
}

impl Transport for UsbTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let mut buf = self.out.allocate(data.len());
        buf.extend_from_slice(data);
        self.out.submit(buf);
        match self.out.wait_next_complete(WRITE_TIMEOUT) {
            Some(c) => c.status.map_err(|e| TransportError::Io(e.to_string())),
            None => {
                self.out.cancel_all();
                let _ = self.out.wait_next_complete(Duration::from_millis(500));
                Err(TransportError::Timeout(WRITE_TIMEOUT))
            }
        }
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        self.read_once(timeout)?
            .ok_or(TransportError::Timeout(timeout))
    }

    fn drain(&mut self) {
        for _ in 0..8 {
            match self.read_once(Duration::from_millis(100)) {
                Ok(Some(v)) if !v.is_empty() => continue,
                _ => break,
            }
        }
    }
}
