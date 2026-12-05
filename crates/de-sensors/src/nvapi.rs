// SPDX-License-Identifier: GPL-3.0-or-later
//! GPU-Kernspannung bei NVIDIA über NvAPI (`nvapi64.dll`, kommt mit dem Treiber).
//!
//! NVML liefert keine Spannung. NvAPI hat dafür die nicht öffentlich dokumentierte Funktion
//! `NvAPI_GPU_ClientVoltRailsGetStatus`. Funktions-IDs, Struktur (0x4C Byte, Version 1,
//! Mikrovolt an 0x28/0x2C) und Umrechnung wie in LibreHardwareMonitor (`NvApi.cs`,
//! `NvidiaGpu.cs`, MPL-2.0). Gelesen wird nur; die DLL wird nur aus System32 geladen.

use std::ffi::c_void;
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR};

type Handle = *mut c_void;
type FnQuery = unsafe extern "C" fn(u32) -> *mut c_void;
type FnInit = unsafe extern "C" fn() -> i32;
type FnEnum = unsafe extern "C" fn(*mut [Handle; 64], *mut u32) -> i32;
type FnVolt = unsafe extern "C" fn(Handle, *mut VoltRails) -> i32;

const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_CLIENT_VOLT_RAILS_GET_STATUS: u32 = 0x465F_9BCF;

#[repr(C)]
struct VoltRails {
    version: u32,
    reserved: [u32; 9],
    core_microvolts: u32,
    core_microvolts_high: u32,
    rest: [u32; 7],
}

const _: () = assert!(std::mem::size_of::<VoltRails>() == 0x4C);
/// `MAKE_NVAPI_VERSION`: Größe | (Version << 16).
const VOLT_RAILS_VERSION: u32 = 0x4C | (1 << 16);

pub struct NvApi {
    lib: HMODULE,
    gpu: Handle,
    volt: FnVolt,
}

// Der GPU-Handle ist ein Wert der Bibliothek und wird nur hier benutzt.
unsafe impl Send for NvApi {}

impl NvApi {
    pub fn load() -> Option<Self> {
        unsafe {
            let lib = LoadLibraryExW(
                &HSTRING::from("nvapi64.dll"),
                None,
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .ok()?;
            let found = (|| {
                let q = GetProcAddress(lib, PCSTR(c"nvapi_QueryInterface".as_ptr() as _))?;
                let query: FnQuery = std::mem::transmute(q);
                let get = |id: u32| {
                    let p = query(id);
                    (!p.is_null()).then_some(p)
                };
                let init: FnInit = std::mem::transmute(get(ID_INITIALIZE)?);
                let enum_gpus: FnEnum = std::mem::transmute(get(ID_ENUM_PHYSICAL_GPUS)?);
                let volt: FnVolt = std::mem::transmute(get(ID_CLIENT_VOLT_RAILS_GET_STATUS)?);
                if init() != 0 {
                    return None;
                }
                let mut handles = [std::ptr::null_mut(); 64];
                let mut n = 0u32;
                if enum_gpus(&mut handles, &mut n) != 0 || n == 0 {
                    return None;
                }
                Some((handles[0], volt))
            })();
            match found {
                Some((gpu, volt)) => {
                    let s = NvApi { lib, gpu, volt };
                    // Wie LibreHardwareMonitor: nur anbieten, wenn der erste Aufruf klappt.
                    s.core_voltage().map(|_| s)
                }
                None => {
                    let _ = FreeLibrary(lib);
                    None
                }
            }
        }
    }

    /// Kernspannung der ersten NVIDIA-GPU in Volt.
    pub fn core_voltage(&self) -> Option<f64> {
        let mut s = VoltRails {
            version: VOLT_RAILS_VERSION,
            reserved: [0; 9],
            core_microvolts: 0,
            core_microvolts_high: 0,
            rest: [0; 7],
        };
        if unsafe { (self.volt)(self.gpu, &mut s) } != 0 {
            return None;
        }
        let uv = ((s.core_microvolts_high as u64) << 32) | s.core_microvolts as u64;
        let v = uv as f64 / 1_000_000.0;
        (0.0..3.0).contains(&v).then_some(v)
    }
}

impl Drop for NvApi {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.lib);
        }
    }
}
