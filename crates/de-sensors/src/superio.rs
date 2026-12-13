// SPDX-License-Identifier: GPL-3.0-or-later
//! Mainboard-Lüfter über den Super-I/O-Chip, mit dem PawnIO-Modul `LpcIO`.
//!
//! Unterstützt ist nur der Nuvoton NCT6798D (z. B. ASUS ROG STRIX B550-F GAMING WIFI II).
//! Erkennung, Register und Formeln wie in LibreHardwareMonitor (`LpcIO.cs`, `LpcPort.cs`,
//! `Nct677X.cs`, MPL-2.0):
//! - Konfigurationsmodus an Port 0x2E bzw. 0x4E: zweimal 0x87 schreiben, verlassen mit 0xAA.
//! - Chip-ID-Register 0x20 = 0xD4, Revision 0x21 = 0x2B → NCT6798D.
//! - Logisches Gerät 0x0B (Hardware-Monitor), Basisadresse aus 0x60/0x61.
//! - Register lesen: Bank in Register 0x4E (über Basis+5/Basis+6), dann Register, Wert an
//!   Basis+6.
//! - Hersteller-Kennung aus 0x804F/0x004F muss 0x5CA3 (Nuvoton) sein, sonst wird nichts gelesen.
//! - Lüfterzähler (13 Bit) an 0x4B0, 0x4B2 … 0x4BA, 0x4CC: `Drehzahl = 1 350 000 / Zähler`.
//! - Ansteuerung der Lüfter (PWM-Ausgang, 0–255) an 0x001, 0x003, 0x011, 0x013, 0x015, 0xA09,
//!   0xB09: `Prozent = Wert / 2,55` (in LibreHardwareMonitor „Control“).
//!
//! Geschrieben werden nur die Auswahl- und Adressbytes dieser Abfolge, nie Einstellungen des
//! Chips (kein Lüftersteuern, kein Aufheben der Sperre).

use super::pawnio::{Device, PciLock};

const LPC_MODULE: &[u8] = include_bytes!("../pawnio/LpcIO.bin");

const PORTS: [u64; 2] = [0x2E, 0x4E];
const NCT6798D: (u64, u64) = (0xD4, 0x2B);
const HWM_LDN: u64 = 0x0B;
const FAN_COUNT_REGS: [u16; 7] = [0x4B0, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC];
const PWM_OUT_REGS: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0xA09, 0xB09];
const MAX_FAN_COUNT: u32 = 0x1FFF;
const MIN_FAN_COUNT: u32 = 0x15;
const NUVOTON_VENDOR_ID: u16 = 0x5CA3;

pub struct Board {
    dev: Device,
    base: u64,
}

impl Board {
    /// Sucht einen bekannten Super-I/O-Chip. `None`, wenn PawnIO fehlt oder der Chip nicht
    /// unterstützt ist.
    pub fn open() -> Option<Self> {
        let dev = Device::open().ok()?;
        if !dev.load(LPC_MODULE) {
            return None;
        }
        for (slot, port) in PORTS.iter().enumerate() {
            let base = {
                let _lock = PciLock::isa()?;
                detect(&dev, slot as u64, *port)
            };
            if let Some(base) = base {
                let b = Board { dev, base };
                return b.is_nuvoton().then_some(b);
            }
        }
        None
    }

    fn outb(&self, port: u64, value: u64) -> Option<()> {
        self.dev
            .call("ioctl_pio_outb", &[port, value], 0)
            .map(|_| ())
    }

    fn inb(&self, port: u64) -> Option<u8> {
        self.dev.call1("ioctl_pio_inb", port).map(|v| v as u8)
    }

    /// Ein Register des Hardware-Monitors (Bank im oberen Byte).
    fn read(&self, address: u16) -> Option<u8> {
        let (bank, reg) = ((address >> 8) as u64, (address & 0xFF) as u64);
        self.outb(self.base + 5, 0x4E)?;
        self.outb(self.base + 6, bank)?;
        self.outb(self.base + 5, reg)?;
        self.inb(self.base + 6)
    }

    fn is_nuvoton(&self) -> bool {
        let _lock = PciLock::isa();
        matches!(
            (self.read(0x804F), self.read(0x004F)),
            (Some(h), Some(l)) if u16::from_be_bytes([h, l]) == NUVOTON_VENDOR_ID
        )
    }

    /// Drehzahlen aller Lüfteranschlüsse (Index 0 = „Fan #1“). `None` = nicht messbar.
    pub fn fans(&self) -> Vec<Option<f64>> {
        let Some(_lock) = PciLock::isa() else {
            return vec![None; FAN_COUNT_REGS.len()];
        };
        FAN_COUNT_REGS
            .iter()
            .map(|r| {
                let high = self.read(*r)?;
                let low = self.read(r + 1)?;
                fan_rpm(high, low)
            })
            .collect()
    }

    /// Ansteuerung aller Lüfteranschlüsse in Prozent (Index 0 = „Fan #1“), nur gelesen.
    pub fn controls(&self) -> Vec<Option<f64>> {
        let Some(_lock) = PciLock::isa() else {
            return vec![None; PWM_OUT_REGS.len()];
        };
        PWM_OUT_REGS
            .iter()
            .map(|r| self.read(*r).map(|v| v as f64 / 2.55))
            .collect()
    }
}

/// Konfigurationsmodus, Chip erkennen, Basisadresse lesen, Modus verlassen.
fn detect(dev: &Device, slot: u64, port: u64) -> Option<u64> {
    dev.call("ioctl_select_slot", &[slot], 0)?;
    let out = |v: u64| dev.call("ioctl_pio_outb", &[port, v], 0);
    out(0x87)?;
    out(0x87)?;
    let reg = |r: u64| dev.call1("ioctl_superio_inb", r);
    let found = (|| {
        if (reg(0x20)?, reg(0x21)?) != NCT6798D {
            return None;
        }
        dev.call("ioctl_find_bars", &[], 0)?;
        dev.call("ioctl_superio_outb", &[0x07, HWM_LDN], 0)?;
        let a = dev.call1("ioctl_superio_inw", 0x60)?;
        let b = dev.call1("ioctl_superio_inw", 0x60)?;
        valid_base(a, b)
    })();
    let _ = out(0xAA);
    found
}

/// Basisadresse prüfen: zweimal gleich gelesen, plausibel, auf 8 ausgerichtet.
fn valid_base(a: u64, b: u64) -> Option<u64> {
    let a = a & 0xFFFF;
    (a == (b & 0xFFFF) && (0x100..0xFFF8).contains(&a) && a & 7 == 0).then_some(a)
}

/// 13-Bit-Zähler wie in LibreHardwareMonitor (`Update13BitFan`): Zähler am Maximum heißt
/// Stillstand, zu kleine Zähler sind ungültig.
fn fan_rpm(high: u8, low: u8) -> Option<f64> {
    let count = ((high as u32) << 5) | (low as u32 & 0x1F);
    if count >= MAX_FAN_COUNT {
        Some(0.0)
    } else if count >= MIN_FAN_COUNT {
        Some(1.35e6 / count as f64)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_counter() {
        // 1000 U/min: Zähler 1350 = 0b101010_00110 → high 42, low 6.
        assert_eq!(fan_rpm(42, 6), Some(1000.0));
        assert_eq!(fan_rpm(0xFF, 0x1F), Some(0.0), "Stillstand");
        assert_eq!(fan_rpm(0, 3), None);
    }

    #[test]
    fn base_address() {
        assert_eq!(valid_base(0x290, 0x290), Some(0x290));
        assert_eq!(valid_base(0x290, 0x298), None);
        assert_eq!(valid_base(0xFFFF, 0xFFFF), None);
        assert_eq!(valid_base(0, 0), None);
    }

    #[test]
    fn module_is_embedded() {
        assert_eq!(LPC_MODULE.len(), 18076);
    }
}
