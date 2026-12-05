// SPDX-License-Identifier: GPL-3.0-or-later
//! NVIDIA-Werte über NVML (`nvml.dll`), die öffentliche Schnittstelle aus dem NVIDIA-Treiber.
//!
//! Die DLL wird nicht mitgeliefert. Geladen wird sie nur aus dem System32-Ordner oder dem
//! NVSMI-Ordner unter `Program Files` – beide sind für normale Prozesse schreibgeschützt.
//! Das ist wichtig, weil Display Engine mit Adminrechten läuft.

use std::ffi::c_void;
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR};

type Device = *mut c_void;
type Ret = i32;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

// Signaturen aus nvml.h (NVIDIA Management Library, öffentliche API).
type FnInit = unsafe extern "C" fn() -> Ret;
type FnShutdown = unsafe extern "C" fn() -> Ret;
type FnCount = unsafe extern "C" fn(*mut u32) -> Ret;
type FnHandle = unsafe extern "C" fn(u32, *mut Device) -> Ret;
type FnTemp = unsafe extern "C" fn(Device, u32, *mut u32) -> Ret;
type FnUtil = unsafe extern "C" fn(Device, *mut Utilization) -> Ret;
type FnMem = unsafe extern "C" fn(Device, *mut Memory) -> Ret;
type FnClock = unsafe extern "C" fn(Device, u32, *mut u32) -> Ret;
type FnU32 = unsafe extern "C" fn(Device, *mut u32) -> Ret;

const NVML_SUCCESS: Ret = 0;
const NVML_TEMPERATURE_GPU: u32 = 0;
const NVML_CLOCK_GRAPHICS: u32 = 0;

pub struct Nvml {
    lib: HMODULE,
    shutdown: FnShutdown,
    devices: Vec<Device>,
    temp: Option<FnTemp>,
    util: Option<FnUtil>,
    mem: Option<FnMem>,
    clock: Option<FnClock>,
    fan: Option<FnU32>,
    power: Option<FnU32>,
}

// Die Gerätezeiger sind Handles der Bibliothek und nur in dieser Struktur benutzt.
unsafe impl Send for Nvml {}

/// Werte einer GPU; was der Treiber nicht liefert, bleibt `None`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Gpu {
    pub load: Option<f64>,
    pub temp: Option<f64>,
    pub clock: Option<f64>,
    pub fan: Option<f64>,
    pub power: Option<f64>,
    pub vram_used: Option<f64>,
    pub vram_total: Option<f64>,
}

unsafe fn sym<T: Copy>(lib: HMODULE, name: &[u8]) -> Option<T> {
    let p = unsafe { GetProcAddress(lib, PCSTR(name.as_ptr())) }?;
    // SAFETY: Aufrufer gibt den passenden Funktionstyp aus nvml.h an.
    Some(unsafe { std::mem::transmute_copy::<_, T>(&p) })
}

impl Nvml {
    /// Lädt NVML, falls ein NVIDIA-Treiber installiert ist.
    pub fn load() -> Option<Self> {
        unsafe {
            let lib = LoadLibraryExW(
                &HSTRING::from("nvml.dll"),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .or_else(|_| {
                let pf = std::env::var("ProgramW6432")
                    .or_else(|_| std::env::var("ProgramFiles"))
                    .unwrap_or_else(|_| r"C:\Program Files".into());
                let p = format!(r"{pf}\NVIDIA Corporation\NVSMI\nvml.dll");
                LoadLibraryExW(&HSTRING::from(p), None, Default::default())
            })
            .ok()?;
            let init: Option<FnInit> = sym(lib, b"nvmlInit_v2\0");
            let shutdown: Option<FnShutdown> = sym(lib, b"nvmlShutdown\0");
            let count: Option<FnCount> = sym(lib, b"nvmlDeviceGetCount_v2\0");
            let handle: Option<FnHandle> = sym(lib, b"nvmlDeviceGetHandleByIndex_v2\0");
            let (Some(init), Some(shutdown), Some(count), Some(handle)) =
                (init, shutdown, count, handle)
            else {
                let _ = FreeLibrary(lib);
                return None;
            };
            if init() != NVML_SUCCESS {
                let _ = FreeLibrary(lib);
                return None;
            }
            let mut n = 0u32;
            let mut devices = Vec::new();
            if count(&mut n) == NVML_SUCCESS {
                for i in 0..n.min(8) {
                    let mut d: Device = std::ptr::null_mut();
                    if handle(i, &mut d) == NVML_SUCCESS {
                        devices.push(d);
                    }
                }
            }
            Some(Self {
                lib,
                shutdown,
                devices,
                temp: sym(lib, b"nvmlDeviceGetTemperature\0"),
                util: sym(lib, b"nvmlDeviceGetUtilizationRates\0"),
                mem: sym(lib, b"nvmlDeviceGetMemoryInfo\0"),
                clock: sym(lib, b"nvmlDeviceGetClockInfo\0"),
                fan: sym(lib, b"nvmlDeviceGetFanSpeed\0"),
                power: sym(lib, b"nvmlDeviceGetPowerUsage\0"),
            })
        }
    }

    /// Werte der GPU Nummer `i` (0 = erste NVIDIA-GPU).
    pub fn read(&self, i: usize) -> Gpu {
        let mut g = Gpu::default();
        let Some(&d) = self.devices.get(i) else {
            return g;
        };
        unsafe {
            if let Some(f) = self.temp {
                let mut v = 0u32;
                if f(d, NVML_TEMPERATURE_GPU, &mut v) == NVML_SUCCESS {
                    g.temp = Some(v as f64);
                }
            }
            if let Some(f) = self.util {
                let mut u = Utilization::default();
                if f(d, &mut u) == NVML_SUCCESS {
                    g.load = Some(u.gpu as f64);
                }
            }
            if let Some(f) = self.mem {
                let mut m = Memory::default();
                if f(d, &mut m) == NVML_SUCCESS {
                    g.vram_used = Some(m.used as f64);
                    g.vram_total = Some(m.total as f64);
                }
            }
            if let Some(f) = self.clock {
                let mut v = 0u32;
                if f(d, NVML_CLOCK_GRAPHICS, &mut v) == NVML_SUCCESS {
                    g.clock = Some(v as f64);
                }
            }
            if let Some(f) = self.fan {
                let mut v = 0u32;
                if f(d, &mut v) == NVML_SUCCESS {
                    g.fan = Some(v as f64);
                }
            }
            if let Some(f) = self.power {
                let mut v = 0u32;
                // Milliwatt
                if f(d, &mut v) == NVML_SUCCESS {
                    g.power = Some(v as f64 / 1000.0);
                }
            }
        }
        g
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            let _ = FreeLibrary(self.lib);
        }
    }
}
