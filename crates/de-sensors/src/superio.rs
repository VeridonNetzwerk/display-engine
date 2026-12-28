// SPDX-License-Identifier: GPL-3.0-or-later
//! Mainboard fan via the Super I/O chip, using the PawnIO module `LpcIO`.
//!
//! Only the Nuvoton NCT6798D is supported (e.g. ASUS ROG STRIX B550-F GAMING WIFI II). Detection,
//! registers and formulas as in LibreHardwareMonitor (`LpcIO.cs`, `LpcPort.cs`,
//! `Nct677X.cs`, MPL-2.0):
//! - Configuration mode at port 0x2E or 0x4E: write 0x87 twice, leave with 0xAA.
//! - Chip ID register 0x20 = 0xD4, revision 0x21 = 0x2B → NCT6798D.
//! - Logical device 0x0B (hardware monitor), base address from 0x60/0x61.
//! - Read register: bank in register 0x4E (via base+5/base+6), then register, value at
//!   base+6.
//! - Manufacturer ID from 0x804F/0x004F must be 0x5CA3 (Nuvoton), otherwise nothing is read.
//! - Fan counter (13 bit) at 0x4B0, 0x4B2 … 0x4BA, 0x4CC: `RPM = 1 350 000 / counter`.
//! - Fan control (PWM output, 0–255) at 0x001, 0x003, 0x011, 0x013, 0x015, 0xA09,
//!   0xB09: `Percent = value / 2.55` ("Control" in LibreHardwareMonitor).
//!
//! Only the selection and address bytes of this sequence are written, never chip settings (no fan
//! control, no lifting of the lock).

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
    /// Looks for a known Super I/O chip. `None` if PawnIO is missing or the chip is not supported.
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

    /// A register of the hardware monitor (bank in the upper byte).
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

    /// RPM of all fan headers (index 0 = "Fan #1"). `None` = not measurable.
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

    /// Control of all fan headers in percent (index 0 = "Fan #1"), read only.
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

/// Configuration mode, detect chip, read base address, leave mode.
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

/// Check base address: read twice identically, plausible, aligned to 8.
fn valid_base(a: u64, b: u64) -> Option<u64> {
    let a = a & 0xFFFF;
    (a == (b & 0xFFFF) && (0x100..0xFFF8).contains(&a) && a & 7 == 0).then_some(a)
}

/// 13-bit counter as in LibreHardwareMonitor (`Update13BitFan`): counter at maximum means
/// standstill, too small counters are invalid.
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
        // 1000 RPM: counter 1350 = 0b101010_00110 → high 42, low 6.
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
