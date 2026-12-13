// SPDX-License-Identifier: GPL-3.0-or-later
//! Leistungsindikatoren (PDH): CPU-Last je Kern, CPU-Takt, Netz, GPU-Last und VRAM.
//!
//! Die Zähler sind dieselben, die der Task-Manager zeigt. Englische Namen
//! (`PdhAddEnglishCounterW`) funktionieren in jeder Windows-Sprache.

use crate::Readings;
use std::collections::BTreeMap;
use windows::Win32::System::Performance::*;
use windows::core::HSTRING;

/// Welche Gruppen diese Runde gebraucht werden.
#[derive(Debug, Clone, Copy, Default)]
pub struct Groups {
    pub cpu: bool,
    pub clock: bool,
    pub net: bool,
    pub gpu: bool,
}

#[derive(Default)]
pub struct Pdh {
    query: Option<PDH_HQUERY>,
    /// Pfad → Zähler; `None`, wenn es den Zähler auf diesem PC nicht gibt.
    counters: BTreeMap<&'static str, Option<PDH_HCOUNTER>>,
    /// Wurde schon einmal gesammelt? Raten brauchen zwei Messungen.
    primed: bool,
}

// Die Handles gehören nur dieser Struktur.
unsafe impl Send for Pdh {}

/// `PDH_FMT_DOUBLE | PDH_FMT_NOCAP100` (0x8000 aus pdh.h): Werte über 100 % nicht abschneiden.
const FMT: PDH_FMT = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x0000_8000);

const CPU_TOTAL: &str = r"\Processor Information(_Total)\% Processor Utility";
const CPU_CORES: &str = r"\Processor Information(*)\% Processor Utility";
const CPU_BASE_MHZ: &str = r"\Processor Information(_Total)\Processor Frequency";
const CPU_PERF: &str = r"\Processor Information(_Total)\% Processor Performance";
const NET_DOWN: &str = r"\Network Interface(*)\Bytes Received/sec";
const NET_UP: &str = r"\Network Interface(*)\Bytes Sent/sec";
const GPU_ENGINE: &str = r"\GPU Engine(*)\Utilization Percentage";
const GPU_MEM: &str = r"\GPU Adapter Memory(*)\Dedicated Usage";

impl Drop for Pdh {
    fn drop(&mut self) {
        if let Some(q) = self.query.take() {
            unsafe {
                PdhCloseQuery(q);
            }
        }
    }
}

impl Pdh {
    fn counter(&mut self, path: &'static str) -> Option<PDH_HCOUNTER> {
        if let Some(c) = self.counters.get(path) {
            return *c;
        }
        let q = match self.query {
            Some(q) => q,
            None => {
                let mut q = PDH_HQUERY::default();
                if unsafe { PdhOpenQueryW(None, 0, &mut q) } != 0 {
                    return None;
                }
                self.query = Some(q);
                q
            }
        };
        let mut c = PDH_HCOUNTER::default();
        let ok = unsafe { PdhAddEnglishCounterW(q, &HSTRING::from(path), 0, &mut c) } == 0;
        let c = ok.then_some(c);
        self.counters.insert(path, c);
        // Ein neuer Zähler braucht wieder zwei Messungen.
        self.primed = false;
        c
    }

    /// `gpu_tag`: nur Instanzen dieser GPU zählen (`luid_0x…_0x…`), sonst alle.
    pub fn collect(&mut self, g: Groups, gpu_tag: Option<&str>, out: &mut Readings) {
        let mut wanted: Vec<&'static str> = Vec::new();
        if g.cpu {
            wanted.extend([CPU_TOTAL, CPU_CORES]);
        }
        if g.clock {
            wanted.extend([CPU_BASE_MHZ, CPU_PERF]);
        }
        if g.net {
            wanted.extend([NET_DOWN, NET_UP]);
        }
        if g.gpu {
            wanted.extend([GPU_ENGINE, GPU_MEM]);
        }
        if wanted.is_empty() {
            return;
        }
        for p in &wanted {
            self.counter(p);
        }
        let Some(q) = self.query else {
            return;
        };
        if unsafe { PdhCollectQueryData(q) } != 0 {
            return;
        }
        if !self.primed {
            self.primed = true;
            return;
        }
        if g.cpu {
            if let Some(v) = self.single(CPU_TOTAL) {
                out.insert("cpu.load".into(), v.clamp(0.0, 100.0));
            }
            let mut cores: Vec<((u32, u32), f64)> = self
                .array(CPU_CORES)
                .into_iter()
                .filter_map(|(name, v)| {
                    // Instanzen heißen „Gruppe,Kern“, dazu „_Total“ und „0,_Total“.
                    let (a, b) = name.split_once(',')?;
                    Some(((a.parse().ok()?, b.parse().ok()?), v))
                })
                .collect();
            cores.sort_by_key(|c| c.0);
            for (i, (_, v)) in cores.into_iter().enumerate() {
                out.insert(format!("cpu.core.{i}.load"), v.clamp(0.0, 100.0));
            }
        }
        if g.clock
            && let (Some(base), Some(perf)) = (self.single(CPU_BASE_MHZ), self.single(CPU_PERF))
        {
            out.insert("cpu.clock".into(), base * perf / 100.0);
        }
        if g.net {
            let sum = |v: Vec<(String, f64)>| {
                v.into_iter()
                    .filter(|(n, _)| !n.to_ascii_lowercase().contains("loopback"))
                    .map(|(_, x)| x)
                    .sum::<f64>()
            };
            if self.counters.get(NET_DOWN).is_some_and(Option::is_some) {
                out.insert("net.down".into(), sum(self.array(NET_DOWN)));
                out.insert("net.up".into(), sum(self.array(NET_UP)));
            }
        }
        if g.gpu {
            // Wie der Task-Manager: je Engine die Summe über alle Prozesse, davon das Maximum.
            let mine = |n: &str| gpu_tag.is_none_or(|t| n.to_ascii_lowercase().contains(t));
            let mut engines: BTreeMap<String, f64> = BTreeMap::new();
            for (name, v) in self.array(GPU_ENGINE).into_iter().filter(|(n, _)| mine(n)) {
                if let Some(i) = name.find("_luid_") {
                    *engines.entry(name[i..].to_string()).or_default() += v;
                }
            }
            if self.counters.get(GPU_ENGINE).is_some_and(Option::is_some) {
                let load = engines.values().cloned().fold(0.0, f64::max);
                out.insert("gpu.load".into(), load.clamp(0.0, 100.0));
            }
            let mem = self
                .array(GPU_MEM)
                .into_iter()
                .filter(|(n, _)| mine(n))
                .map(|(_, v)| v)
                .fold(0.0, f64::max);
            if self.counters.get(GPU_MEM).is_some_and(Option::is_some) {
                out.insert("gpu.vram.used".into(), mem);
            }
        }
    }

    fn single(&self, path: &str) -> Option<f64> {
        let c = (*self.counters.get(path)?)?;
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let r = unsafe { PdhGetFormattedCounterValue(c, FMT, None, &mut v) };
        (r == 0 && v.CStatus == 0).then_some(unsafe { v.Anonymous.doubleValue })
    }

    fn array(&self, path: &str) -> Vec<(String, f64)> {
        let Some(Some(c)) = self.counters.get(path).copied() else {
            return Vec::new();
        };
        let fmt = FMT;
        let mut size = 0u32;
        let mut count = 0u32;
        unsafe {
            let _ = PdhGetFormattedCounterArrayW(c, fmt, &mut size, &mut count, None);
            if size == 0 {
                return Vec::new();
            }
            // Puffer mit passender Ausrichtung anlegen.
            let item = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> =
                Vec::with_capacity((size as usize).div_ceil(item));
            let r =
                PdhGetFormattedCounterArrayW(c, fmt, &mut size, &mut count, Some(buf.as_mut_ptr()));
            if r != 0 {
                return Vec::new();
            }
            // Nie mehr Einträge als Platz da ist (die Liste kann zwischen den Aufrufen wachsen).
            buf.set_len((count as usize).min(buf.capacity()));
            buf.iter()
                .filter(|i| i.FmtValue.CStatus == 0)
                .map(|i| {
                    (
                        i.szName.to_string().unwrap_or_default(),
                        i.FmtValue.Anonymous.doubleValue,
                    )
                })
                .collect()
        }
    }
}
