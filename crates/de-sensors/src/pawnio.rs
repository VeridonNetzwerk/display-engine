// SPDX-License-Identifier: GPL-3.0-or-later
//! CPU temperature and performance via the PawnIO driver (<https://pawnio.eu>).
//!
//! PawnIO runs small, signed modules in the kernel. Display Engine embeds two unmodified modules
//! from the official release (see `pawnio/README.md`) and only calls their read functions:
//! - AMD Zen (family 17h–1Ah), `AMDFamily17`: temperature from SMN `0x59800`, energy counter from
//!   MSR `0xC0010299`/`0xC001029B`. Formulas as in LibreHardwareMonitor (`Amd17Cpu.cs`).
//! - Intel, `IntelMSR`: TjMax from MSR `0x1A2`, package temperature from `0x1B1`, energy from
//!   `0x606`/`0x611`.
//! - AMD Zen 2/3 additionally the core voltage from the SVI2 telemetry (SMN `0x5A000` ff.),
//!   addresses and formula as in LibreHardwareMonitor (`Amd17Cpu.cs`, MPL-2.0).
//! - Mainboard fans via `LpcIO` (Super-I/O), see `superio.rs`.
//!
//! The driver only allows administrators. Without the driver or without admin rights the values are
//! simply missing. The device is opened once and kept open; a read costs two short
//! `DeviceIoControl` calls.

use std::time::Instant;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::w;

const AMD_MODULE: &[u8] = include_bytes!("../pawnio/AMDFamily17.bin");
const INTEL_MODULE: &[u8] = include_bytes!("../pawnio/IntelMSR.bin");

/// `CTL_CODE(41394, f, METHOD_BUFFERED, FILE_ANY_ACCESS)` from `PawnIO/ioctl.h`.
const fn ctl(f: u32) -> u32 {
    (41394 << 16) | (f << 2)
}
const IOCTL_LOAD_BINARY: u32 = ctl(0x821);
const IOCTL_EXECUTE_FN: u32 = ctl(0x841);

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

/// State of the driver, for a hint in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Driver not installed.
    Missing,
    /// Driver present, but Display Engine runs without admin rights.
    NeedsAdmin,
    /// Driver present, but no matching module for this CPU.
    Unsupported,
    Ready,
}

pub(crate) struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// A handle to a device may be used by every thread.
unsafe impl Send for Device {}

impl Device {
    pub(crate) fn open() -> Result<Self, Status> {
        let h = unsafe {
            CreateFileW(
                w!(r"\\?\GLOBALROOT\Device\PawnIO"),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        };
        h.map(Device).map_err(|e| {
            if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
                Status::NeedsAdmin
            } else {
                Status::Missing
            }
        })
    }

    pub(crate) fn load(&self, module: &[u8]) -> bool {
        unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_LOAD_BINARY,
                Some(module.as_ptr() as *const _),
                module.len() as u32,
                None,
                0,
                None,
                None,
            )
            .is_ok()
        }
    }

    /// Calls a function of the loaded module with an input value and returns the first output
    /// value.
    pub(crate) fn call1(&self, name: &str, arg: u64) -> Option<u64> {
        self.call(name, &[arg], 1).map(|o| o[0])
    }

    /// Calls a function of the loaded module. Input: 32-byte name (ASCII, padded with nulls), then
    /// the values as u64. Returns exactly `outs` output values.
    pub(crate) fn call(&self, name: &str, args: &[u64], outs: usize) -> Option<Vec<u64>> {
        if name.len() >= 32 || args.len() > 8 || outs > 8 {
            return None;
        }
        let mut input = vec![0u8; 32 + args.len() * 8];
        input[..name.len()].copy_from_slice(name.as_bytes());
        for (i, a) in args.iter().enumerate() {
            input[32 + i * 8..40 + i * 8].copy_from_slice(&a.to_le_bytes());
        }
        let mut out = vec![0u64; outs.max(1)];
        let mut got = 0u32;
        unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_EXECUTE_FN,
                Some(input.as_ptr() as *const _),
                input.len() as u32,
                Some(out.as_mut_ptr() as *mut _),
                (outs * 8) as u32,
                Some(&mut got),
                None,
            )
            .ok()?;
        }
        out.truncate(outs);
        (got as usize >= outs * 8).then_some(out)
    }
}

/// CPU manufacturer from `cpuid`.
fn vendor() -> [u8; 12] {
    #[cfg(target_arch = "x86_64")]
    {
        let r = std::arch::x86_64::__cpuid(0);
        let mut v = [0u8; 12];
        v[..4].copy_from_slice(&r.ebx.to_le_bytes());
        v[4..8].copy_from_slice(&r.edx.to_le_bytes());
        v[8..].copy_from_slice(&r.ecx.to_le_bytes());
        v
    }
    #[cfg(not(target_arch = "x86_64"))]
    [0u8; 12]
}

/// CPU family and model from `cpuid` (extended fields included, as documented for AMD/Intel).
pub(crate) fn family_model() -> (u32, u32) {
    #[cfg(target_arch = "x86_64")]
    {
        let eax = std::arch::x86_64::__cpuid(1).eax;
        let base = (eax >> 8) & 0xF;
        let (mut family, mut model) = (base, (eax >> 4) & 0xF);
        if base == 0xF {
            family += (eax >> 20) & 0xFF;
        }
        if base == 0xF || base == 0x6 {
            model |= (eax >> 12) & 0xF0;
        }
        (family, model)
    }
    #[cfg(not(target_arch = "x86_64"))]
    (0, 0)
}

/// SMN address of the core voltage (SVI2, level 0) for a Zen model. As in LibreHardwareMonitor
/// (`Amd17Cpu.cs`): Zen 2 (model 0x71) and Zen 3 (0x21) read
/// `0x5A010`, Threadripper 3000 (0x31) `0x5A014`, Zen/Zen+ `0x5A00C`. Zen 4/5 (0x61, 0x44)
/// do not provide usable values there (also disabled there).
fn svi_core_addr(family: u32, model: u32) -> Option<u32> {
    const SVI: u32 = 0x0005_A000;
    if !(family == 0x17 || family == 0x19) {
        return None;
    }
    match model {
        0x61 | 0x44 => None,
        0x31 => Some(SVI + 0x14),
        0x71 | 0x21 => Some(SVI + 0x10),
        _ if family == 0x17 => Some(SVI + 0xC),
        _ => None,
    }
}

/// Voltage from an SVI2 telemetry value: `1.55 V − 6.25 mV × VID` (bits 23–16).
fn svi_volts(raw: u32) -> f64 {
    1.550 - 0.00625 * ((raw >> 16) & 0xFF) as f64
}

#[derive(Clone, Copy)]
enum Kind {
    Amd { offset: f64, svi: Option<u32> },
    Intel { tjmax: f64 },
}

/// Opened driver with loaded module.
pub struct Cpu {
    dev: Device,
    kind: Kind,
    /// Joules per counter step.
    energy_unit: f64,
    last: Option<(u32, Instant)>,
}

/// Mutex that all programs with PCI access share (LibreHardwareMonitor, HWiNFO, etc.). The AMD
/// module requires it for SMN read accesses (index/data register).
pub(crate) struct PciLock(HANDLE);

impl PciLock {
    fn take() -> Option<Self> {
        Self::named(w!(r"Global\Access_PCI"))
    }

    /// Mutex for the ISA bus (Super-I/O); `LpcIO` requires it.
    pub(crate) fn isa() -> Option<Self> {
        Self::named(w!(r"Global\Access_ISABUS.HTP.Method"))
    }

    fn named(name: windows::core::PCWSTR) -> Option<Self> {
        unsafe {
            let h = CreateMutexW(None, false, name).ok()?;
            let r = WaitForSingleObject(h, 50);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                Some(PciLock(h))
            } else {
                let _ = CloseHandle(h);
                None
            }
        }
    }
}

impl Drop for PciLock {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Known deviation between Tctl and the actual temperature (only older Ryzen), as in
/// LibreHardwareMonitor.
fn amd_offset(name: &str) -> f64 {
    if ["1600X", "1700X", "1800X"].iter().any(|m| name.contains(m)) {
        -20.0
    } else if name.contains("2700X") {
        -10.0
    } else if name.contains("Threadripper 19") || name.contains("Threadripper 29") {
        -27.0
    } else {
        0.0
    }
}

impl Cpu {
    /// Opens the driver and loads the module for this CPU.
    pub fn open() -> Result<Self, Status> {
        let dev = Device::open()?;
        let (module, msr_unit, amd) = match &vendor() {
            b"AuthenticAMD" => (AMD_MODULE, 0xC001_0299, true),
            b"GenuineIntel" => (INTEL_MODULE, 0x606, false),
            _ => return Err(Status::Unsupported),
        };
        // The module checks itself whether it matches the CPU (e.g. AMD Family 17h–1Ah).
        if !dev.load(module) {
            return Err(Status::Unsupported);
        }
        let kind = if amd {
            let name = super::extra::cpu_name().unwrap_or_default();
            let (family, model) = family_model();
            Kind::Amd {
                offset: amd_offset(&name),
                svi: svi_core_addr(family, model),
            }
        } else {
            let t = dev
                .call1("ioctl_read_msr", 0x1A2)
                .map(|v| ((v >> 16) & 0xFF) as f64)
                .filter(|t| *t > 0.0)
                .unwrap_or(100.0);
            Kind::Intel { tjmax: t }
        };
        let energy_unit = dev
            .call1("ioctl_read_msr", msr_unit)
            .map(|v| 1.0 / (1u64 << ((v >> 8) & 0x1F)) as f64)
            .unwrap_or(0.0);
        Ok(Cpu {
            dev,
            kind,
            energy_unit,
            last: None,
        })
    }

    /// Temperature in °C.
    pub fn temp(&self) -> Option<f64> {
        let t = match self.kind {
            Kind::Amd { offset, .. } => {
                let raw = {
                    let _lock = PciLock::take()?;
                    self.dev.call1("ioctl_read_smn", 0x0005_9800)? as u32
                };
                zen_temp(raw) + offset
            }
            Kind::Intel { tjmax } => {
                let raw = self.dev.call1("ioctl_read_msr", 0x1B1)?;
                tjmax - ((raw >> 16) & 0x7F) as f64
            }
        };
        (-20.0..=150.0).contains(&t).then_some(t)
    }

    /// Core voltage in volts (only AMD Zen up to Zen 3, from the SVI2 telemetry).
    pub fn voltage(&self) -> Option<f64> {
        let Kind::Amd {
            svi: Some(addr), ..
        } = self.kind
        else {
            return None;
        };
        let (tfn, raw) = {
            let _lock = PciLock::take()?;
            let tfn = self.dev.call1("ioctl_read_smn", 0x0005_A008)? as u32;
            (tfn, self.dev.call1("ioctl_read_smn", addr as u64)? as u32)
        };
        // Bit 0 of the TFN mask set: Level 0 has no telemetry.
        if tfn & 1 != 0 {
            return None;
        }
        let v = svi_volts(raw);
        (0.2..=2.0).contains(&v).then_some(v)
    }

    /// Power of the CPU package in watts, from the energy counter. Requires two calls.
    pub fn power(&mut self) -> Option<f64> {
        if self.energy_unit <= 0.0 {
            return None;
        }
        let msr = match self.kind {
            Kind::Amd { .. } => 0xC001_029B,
            Kind::Intel { .. } => 0x611,
        };
        let now = Instant::now();
        let e = self.dev.call1("ioctl_read_msr", msr)? as u32;
        let prev = self.last.replace((e, now))?;
        let dt = now.duration_since(prev.1).as_secs_f64();
        if dt < 0.05 {
            // Too short for a meaningful value; keep the old reading.
            self.last = Some(prev);
            return None;
        }
        // 32-bit counter overflows; wrapping_sub computes it correctly.
        let w = e.wrapping_sub(prev.0) as f64 * self.energy_unit / dt;
        (0.0..=1000.0).contains(&w).then_some(w)
    }
}

/// Zen temperature from the raw value of SMN `0x59800` (as in LibreHardwareMonitor).
fn zen_temp(raw: u32) -> f64 {
    let mut t = (raw >> 21) as f64 * 0.125;
    if raw & 0x80000 != 0 || raw & 0x30000 == 0x30000 {
        t -= 49.0;
    }
    t
}

/// State of the driver, without reading values.
pub fn status() -> Status {
    match Cpu::open() {
        Ok(_) => Status::Ready,
        Err(s) => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zen_formula() {
        // 45 °C: 45 / 0.125 = 360 → bits from 21 on.
        assert_eq!(zen_temp(360 << 21), 45.0);
        // With offset bit: raw value 94 °C → 45 °C.
        assert_eq!(zen_temp((752 << 21) | 0x80000), 45.0);
    }

    #[test]
    fn svi2_like_libre_hardware_monitor() {
        // VID 0x48 = 72 → 1.55 − 0.45 = 1.1 V.
        assert!((svi_volts(0x48 << 16) - 1.1).abs() < 1e-9);
        // Ryzen 7 5700X3D: Family 19h, Model 21h.
        assert_eq!(svi_core_addr(0x19, 0x21), Some(0x5A010));
        assert_eq!(svi_core_addr(0x17, 0x71), Some(0x5A010));
        assert_eq!(svi_core_addr(0x17, 0x08), Some(0x5A00C));
        assert_eq!(svi_core_addr(0x19, 0x61), None);
        assert_eq!(svi_core_addr(0x1A, 0x44), None);
    }

    #[test]
    fn ioctl_codes() {
        assert_eq!(IOCTL_LOAD_BINARY, 0xA1B2_2084);
        assert_eq!(IOCTL_EXECUTE_FN, 0xA1B2_2104);
    }

    #[test]
    fn modules_are_embedded() {
        assert_eq!(AMD_MODULE.len(), 10652);
        assert_eq!(INTEL_MODULE.len(), 5452);
    }

    #[test]
    fn old_ryzen_offsets() {
        assert_eq!(amd_offset("AMD Ryzen 7 1700X Eight-Core Processor"), -20.0);
        assert_eq!(amd_offset("AMD Ryzen 7 5700X3D 8-Core Processor"), 0.0);
    }
}
