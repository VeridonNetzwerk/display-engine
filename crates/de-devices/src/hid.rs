// SPDX-License-Identifier: GPL-3.0-or-later
//! Displays, die sich als HID-Gerät melden (Lian Li AIO und TL LCD, Corsair LCD).
//!
//! Quellen (Fakten, kein übernommener Code):
//! - sgtaziz/lian-li-linux (MIT): `hydroshift_lcd/`, `tl_lcd.rs`.
//! - jurkovic-nikola/OpenLinkHub (GPL-3.0): `devices/lcd`, `devices/cc` (Corsair-Berichte).
//!
//! **Sicherheit:** gesendet werden nur Bild- und Anzeige-Einstellungsberichte. Keine
//! Firmware-, Speicher-, Seriennummer-, Pumpen- oder Lüfterbefehle.

use crate::catalog::{Family, Model};
use crate::display::{Display, DisplayError, check_size};
use crate::transport::{Transport, TransportError};
use crate::turzx::encode;
use image::RgbaImage;
use std::time::Duration;

/// Wartezeit auf die Quittung eines Bildes (Lian Li AIO).
const ACK: Duration = Duration::from_millis(20);
const AIO_FPS: u8 = 24;

pub struct HidDisplay<T: Transport> {
    t: T,
    model: Model,
}

/// Lian-Li-Bericht: Kennung, Befehl, Gesamtlänge (4), Paketnummer (3), Länge (2), Daten.
fn lian_report(id: u8, size: usize, cmd: u8, total: usize, n: usize, chunk: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; size];
    p[0] = id;
    p[1] = cmd;
    p[2..6].copy_from_slice(&(total as u32).to_be_bytes());
    p[6..9].copy_from_slice(&(n as u32).to_be_bytes()[1..]);
    p[9..11].copy_from_slice(&(chunk.len() as u16).to_be_bytes());
    p[11..11 + chunk.len()].copy_from_slice(chunk);
    p
}

/// Die Berichte für ein Bild.
fn image_reports(family: Family, jpg: &[u8]) -> Vec<Vec<u8>> {
    let lian = |id, size: usize, cmd| {
        jpg.chunks(size - 11)
            .enumerate()
            .map(|(n, c)| lian_report(id, size, cmd, jpg.len(), n, c))
            .collect()
    };
    match family {
        Family::LianLiAio => lian(0x02, 1024, 0x0E),
        Family::LianLiTl => lian(0x02, 512, 0x46),
        _ => {
            let chunks = jpg.chunks(1024 - 8);
            let last = chunks.len().saturating_sub(1);
            chunks
                .enumerate()
                .map(|(n, c)| {
                    let mut p = vec![0u8; 1024];
                    p[..2].copy_from_slice(&[0x02, 0x05]);
                    p[3] = u8::from(n == last);
                    p[4] = n as u8;
                    p[6..8].copy_from_slice(&(c.len() as u16).to_le_bytes());
                    p[8..8 + c.len()].copy_from_slice(c);
                    p
                })
                .collect()
        }
    }
}

/// Der Helligkeitsbericht; `None`, wenn für die Familie keiner bekannt ist.
fn brightness_report(family: Family, percent: u8) -> Option<Vec<u8>> {
    match family {
        // Betriebsart „Anwendung“, Helligkeit, Drehung, …, Bildrate.
        Family::LianLiAio => {
            let data = [1, percent, 0, 0, 0, 0, 0, AIO_FPS];
            Some(lian_report(0x02, 1024, 0x0C, data.len(), 0, &data))
        }
        // „LcdSetting“, Helligkeit an Stelle 4, Bildrate, Drehung.
        Family::LianLiTl => {
            let data = [5, 0, 0, 0, percent, 30, 0, 0, 0, 0, 0];
            Some(lian_report(0x02, 512, 64, data.len(), 0, &data))
        }
        _ => None,
    }
}

/// Größtes JPEG, das das Gerät annimmt (Corsair: Paketnummer ist ein Byte).
fn max_jpeg(family: Family) -> usize {
    match family {
        Family::LianLiAio => 153_600,
        Family::LianLiTl => 65_535,
        _ => 256 * 1016,
    }
}

impl<T: Transport> HidDisplay<T> {
    pub fn connect(t: T, model: Model) -> Result<Self, DisplayError> {
        let mut d = Self { t, model };
        // Die Lian-Li-AIO zeigt Bilder erst in der Betriebsart „Anwendung“.
        if d.model.family == Family::LianLiAio {
            d.set_brightness(100)?;
        }
        Ok(d)
    }

    fn send(&mut self, reports: &[Vec<u8>]) -> Result<(), DisplayError> {
        let tr = |e: TransportError| DisplayError::Transport(e.to_string());
        for r in reports {
            self.t.send(r).map_err(tr)?;
        }
        // Quittungen abholen, damit sich nichts staut. Ausbleiben ist kein Fehler.
        if self.model.family == Family::LianLiAio {
            let _ = self.t.receive(ACK);
            self.t.drain();
        }
        Ok(())
    }
}

impl<T: Transport> Display for HidDisplay<T> {
    fn model(&self) -> &Model {
        &self.model
    }

    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        check_size(&self.model, frame)?;
        let jpg = encode::jpeg_max(frame, frame.width(), max_jpeg(self.model.family))
            .map_err(|e| DisplayError::Encode(e.to_string()))?;
        let reports = image_reports(self.model.family, &jpg);
        self.send(&reports)
    }

    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError> {
        if percent > 100 {
            return Err(DisplayError::Brightness(percent));
        }
        match brightness_report(self.model.family, percent) {
            Some(r) => self.send(&[r]),
            None => Ok(()),
        }
    }
}

/// Die HID-Verbindung: `send` schreibt genau einen Bericht.
#[cfg(windows)]
pub struct HidTransport(hidapi::HidDevice);

#[cfg(windows)]
impl HidTransport {
    /// Öffnet die erste passende Schnittstelle (bei mehreren gleichen Geräten nach Seriennummer).
    pub fn open(vid: u16, pid: u16, serial: Option<&str>) -> Result<Self, TransportError> {
        let io = |e: hidapi::HidError| TransportError::Io(e.to_string());
        let api = hidapi::HidApi::new().map_err(io)?;
        let fits = |d: &&hidapi::DeviceInfo| {
            d.vendor_id() == vid && d.product_id() == pid && d.interface_number() <= 0
        };
        let info = api
            .device_list()
            .filter(fits)
            .find(|d| serial.is_none() || d.serial_number() == serial)
            .or_else(|| api.device_list().find(fits))
            .ok_or_else(|| TransportError::Io("HID-Gerät nicht gefunden".into()))?;
        Ok(Self(info.open_device(&api).map_err(io)?))
    }

    fn read(&mut self, timeout: Duration) -> Option<Vec<u8>> {
        let mut buf = [0u8; 1024];
        let n = self
            .0
            .read_timeout(&mut buf, timeout.as_millis() as i32)
            .ok()?;
        (n > 0).then(|| buf[..n].to_vec())
    }
}

#[cfg(windows)]
impl Transport for HidTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError> {
        self.0
            .write(data)
            .map(|_| ())
            .map_err(|e| TransportError::Io(e.to_string()))
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        self.read(timeout).ok_or(TransportError::Timeout(timeout))
    }

    fn drain(&mut self) {
        for _ in 0..8 {
            if self.read(Duration::ZERO).is_none() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lian_aio_splits_a_jpeg_into_numbered_reports() {
        let jpg = vec![7u8; 1013 + 5];
        let r = image_reports(Family::LianLiAio, &jpg);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].len(), 1024);
        assert_eq!(r[1][..11], [0x02, 0x0E, 0, 0, 0x03, 0xFA, 0, 0, 1, 0, 5]);
        assert_eq!(r[1][11..16], [7; 5]);
    }

    #[test]
    fn corsair_marks_only_the_last_report() {
        let r = image_reports(Family::CorsairLcd, &vec![1u8; 1016 * 2]);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0][..8], [0x02, 0x05, 0, 0, 0, 0, 0xF8, 0x03]);
        assert_eq!(r[1][..8], [0x02, 0x05, 0, 1, 1, 0, 0xF8, 0x03]);
    }

    #[test]
    fn brightness_reports() {
        let aio = brightness_report(Family::LianLiAio, 40).unwrap();
        assert_eq!(
            aio[..19],
            [2, 0x0C, 0, 0, 0, 8, 0, 0, 0, 0, 8, 1, 40, 0, 0, 0, 0, 0, 24]
        );
        let tl = brightness_report(Family::LianLiTl, 40).unwrap();
        assert_eq!(
            (tl.len(), tl[1], tl[11], tl[15], tl[16]),
            (512, 64, 5, 40, 30)
        );
        assert!(brightness_report(Family::CorsairLcd, 40).is_none());
    }
}
