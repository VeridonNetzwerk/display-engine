// SPDX-License-Identifier: GPL-3.0-or-later
//! GPU values for all vendors via Windows itself, as in the Task Manager:
//! - DXGI: which GPU is the main GPU (the one with the most dedicated VRAM) and its VRAM.
//! - D3DKMT (`KMTQAITYPE_ADAPTERPERFDATA`, `KMTQAITYPE_NODEPERFDATA`, from WDDM 2.4):
//!   temperature, fan speed and clock of the 3D engine.
//!
//! This costs hardly any memory, unlike the GPU vendors' libraries.

use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::*;

pub struct MainGpu {
    pub luid: LUID,
    pub vram_total: u64,
    /// D3DKMT handle of the main GPU (if Windows provides the performance data).
    handle: Option<u32>,
    /// All open handles, so they can be closed again.
    open: Vec<u32>,
}

// Only numeric handles that belong to this structure alone.
unsafe impl Send for MainGpu {}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Perf {
    pub temp: Option<f64>,
    pub fan_rpm: Option<f64>,
    pub clock: Option<f64>,
}

impl MainGpu {
    pub fn find() -> Option<Self> {
        let (luid, vram_total) = main_adapter()?;
        let mut open = Vec::new();
        let mut handle = None;
        unsafe {
            let mut e = D3DKMT_ENUMADAPTERS2::default();
            if D3DKMTEnumAdapters2(&mut e).is_ok() && e.NumAdapters > 0 {
                let mut list = vec![D3DKMT_ADAPTERINFO::default(); e.NumAdapters as usize];
                e.pAdapters = list.as_mut_ptr();
                if D3DKMTEnumAdapters2(&mut e).is_ok() {
                    list.truncate(e.NumAdapters as usize);
                    for a in &list {
                        open.push(a.hAdapter);
                        if a.AdapterLuid.LowPart == luid.LowPart
                            && a.AdapterLuid.HighPart == luid.HighPart
                        {
                            handle = Some(a.hAdapter);
                        }
                    }
                }
            }
        }
        Some(Self {
            luid,
            vram_total,
            handle,
            open,
        })
    }

    /// `luid_0x00000000_0x0000d1a2` – this is how the GPU is named in the performance counters.
    pub fn pdh_tag(&self) -> String {
        format!(
            "luid_0x{:08x}_0x{:08x}",
            self.luid.HighPart as u32, self.luid.LowPart
        )
        .to_ascii_lowercase()
    }

    pub fn perf(&self) -> Perf {
        let mut p = Perf::default();
        let Some(h) = self.handle else {
            return p;
        };
        unsafe {
            let mut a = D3DKMT_ADAPTER_PERFDATA::default();
            if query(h, KMTQAITYPE_ADAPTERPERFDATA, &mut a) {
                // Tenths of a degree Celsius; 0 means "not provided by the driver".
                if a.Temperature > 0 {
                    p.temp = Some(a.Temperature as f64 / 10.0);
                }
                if a.FanRPM > 0 {
                    p.fan_rpm = Some(a.FanRPM as f64);
                }
            }
            // Node 0 is the 3D engine.
            let mut n = D3DKMT_NODE_PERFDATA::default();
            if query(h, KMTQAITYPE_NODEPERFDATA, &mut n) && n.Frequency > 0 {
                p.clock = Some(n.Frequency as f64 / 1_000_000.0);
            }
        }
        p
    }
}

unsafe fn query<T>(h: u32, ty: KMTQUERYADAPTERINFOTYPE, data: &mut T) -> bool {
    let mut q = D3DKMT_QUERYADAPTERINFO {
        hAdapter: h,
        Type: ty,
        pPrivateDriverData: data as *mut T as *mut _,
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok()
}

impl Drop for MainGpu {
    fn drop(&mut self) {
        for h in self.open.drain(..) {
            let c = D3DKMT_CLOSEADAPTER { hAdapter: h };
            unsafe {
                let _ = D3DKMTCloseAdapter(&c);
            }
        }
    }
}

/// Real (not software) GPU with the most dedicated VRAM: (LUID, VRAM in bytes). Name of the main
/// GPU, as reported by the driver (e.g. "NVIDIA GeForce RTX 3080 Ti").
pub fn main_name() -> Option<String> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(u64, String)> = None;
        for i in 0..16 {
            let Ok(a) = f.EnumAdapters1(i) else {
                break;
            };
            let Ok(d) = a.GetDesc1() else {
                continue;
            };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let mem = d.DedicatedVideoMemory as u64;
            if best.as_ref().is_none_or(|b| mem > b.0) {
                let end = d.Description.iter().position(|c| *c == 0).unwrap_or(128);
                best = Some((mem, String::from_utf16_lossy(&d.Description[..end])));
            }
        }
        best.map(|b| b.1)
    }
}

fn main_adapter() -> Option<(LUID, u64)> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(LUID, u64)> = None;
        for i in 0..16 {
            let Ok(a) = f.EnumAdapters1(i) else {
                break;
            };
            let Ok(d) = a.GetDesc1() else {
                continue;
            };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let mem = d.DedicatedVideoMemory as u64;
            if best.is_none_or(|b| mem > b.1) {
                best = Some((d.AdapterLuid, mem));
            }
        }
        best
    }
}
