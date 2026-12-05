// SPDX-License-Identifier: GPL-3.0-or-later
//! Bilder/s des Programms im Vordergrund (Spiel-FPS), über Ereignisse von Windows (ETW).
//!
//! Gezählt werden die „Present“-Aufrufe, mit denen ein Programm ein fertiges Bild abgibt –
//! dieselben Ereignisse, die PresentMon (MIT-Lizenz, Intel) auswertet:
//! - `Microsoft-Windows-DXGI` Ereignis 42 (Present_Start): Direct3D 10/11/12.
//! - `Microsoft-Windows-D3D9` Ereignis 1 (Present_Start): Direct3D 9.
//! - `Microsoft-Windows-DxgKrnl` Ereignisse 0xA6 (Blit), 0xA8 (Flip), 0xAC (PresentHistory):
//!   Ersatz für Programme, die keines der beiden oberen meldet (Vulkan, OpenGL). Nur genutzt,
//!   wenn ein Prozess keine DXGI-/D3D9-Ereignisse hat, damit nichts doppelt zählt.
//!
//! Die Sitzung läuft nur, solange ein Theme `game.fps` zeigt, und filtert schon im Kernel auf
//! diese Ereignis-Nummern. Sie braucht Adminrechte (oder die Gruppe „Leistungsprotokollbenutzer“).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, ENABLE_TRACE_PARAMETERS,
    ENABLE_TRACE_PARAMETERS_VERSION_2, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_FILTER_DESCRIPTOR,
    EVENT_FILTER_TYPE_EVENT_ID, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE,
    ProcessTrace, StartTraceW, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{GUID, PCWSTR, PWSTR};

const SESSION: &str = "DisplayEngineFps";

const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const DXGKRNL: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);

/// Zähler je Prozess: (DXGI/D3D9, DxgKrnl).
static COUNTS: Mutex<Option<HashMap<u32, (u32, u32)>>> = Mutex::new(None);

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    let Some(rec) = (unsafe { rec.as_ref() }) else {
        return;
    };
    let h = &rec.EventHeader;
    let id = h.EventDescriptor.Id;
    let api = (h.ProviderId == DXGI && id == 42) || (h.ProviderId == D3D9 && id == 1);
    let krnl = h.ProviderId == DXGKRNL && matches!(id, 0xA6 | 0xA8 | 0xAC);
    if !api && !krnl {
        return;
    }
    if let Ok(mut g) = COUNTS.lock() {
        let e = g
            .get_or_insert_with(HashMap::new)
            .entry(h.ProcessId)
            .or_default();
        if api {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Puffer für `EVENT_TRACE_PROPERTIES` mit Platz für den Sitzungsnamen dahinter.
fn properties() -> Vec<u64> {
    let size = size_of::<EVENT_TRACE_PROPERTIES>() + 2 * (SESSION.len() + 1);
    let mut buf = vec![0u64; size.div_ceil(8)];
    let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    unsafe {
        (*p).Wnode.BufferSize = size as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1; // QPC-Zeitstempel
        (*p).BufferSize = 64;
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*p).FlushTimer = 1;
        (*p).LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    buf
}

fn stop_session() {
    let name = wide(SESSION);
    let mut buf = properties();
    unsafe {
        let _ = ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            PCWSTR(name.as_ptr()),
            buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
            EVENT_TRACE_CONTROL_STOP,
        );
    }
}

/// Filter „nur diese Ereignis-Nummern“ (`EVENT_FILTER_EVENT_ID`), als Bytes.
fn id_filter(ids: &[u16]) -> Vec<u8> {
    let mut v = vec![1u8, 0]; // FilterIn = TRUE, Reserved
    v.extend((ids.len() as u16).to_le_bytes());
    for id in ids {
        v.extend(id.to_le_bytes());
    }
    v
}

fn enable(h: CONTROLTRACE_HANDLE, guid: &GUID, keywords: u64, ids: &[u16]) -> bool {
    let filter = id_filter(ids);
    let mut desc = EVENT_FILTER_DESCRIPTOR {
        Ptr: filter.as_ptr() as u64,
        Size: filter.len() as u32,
        Type: EVENT_FILTER_TYPE_EVENT_ID,
    };
    let params = ENABLE_TRACE_PARAMETERS {
        Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
        EnableFilterDesc: &mut desc,
        FilterDescCount: 1,
        ..Default::default()
    };
    unsafe {
        EnableTraceEx2(
            h,
            guid,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
            5,
            keywords,
            0,
            0,
            Some(&params),
        ) == ERROR_SUCCESS
    }
}

/// Laufende Sitzung. Beim Löschen wird sie beendet.
pub struct Fps {
    trace: PROCESSTRACE_HANDLE,
    last: (Instant, HashMap<u32, (u32, u32)>),
}

// Die Handles sind nur Zahlen; der Lese-Thread gehört der Sitzung.
unsafe impl Send for Fps {}

impl Fps {
    /// Startet die Sitzung. `None` ohne Rechte.
    pub fn start() -> Option<Self> {
        let name = wide(SESSION);
        let mut h = CONTROLTRACE_HANDLE::default();
        let mut buf = properties();
        let mut r = unsafe {
            StartTraceW(
                &mut h,
                PCWSTR(name.as_ptr()),
                buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
            )
        };
        if r == ERROR_ALREADY_EXISTS {
            // Übrig von einem abgestürzten Lauf.
            stop_session();
            buf = properties();
            r = unsafe {
                StartTraceW(
                    &mut h,
                    PCWSTR(name.as_ptr()),
                    buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                )
            };
        }
        if r != ERROR_SUCCESS {
            return None;
        }
        let ok_api = enable(h, &DXGI, 0x8000_0000_0000_0002, &[42])
            | enable(h, &D3D9, 0x8000_0000_0000_0002, &[1]);
        let ok_krnl = enable(h, &DXGKRNL, 0x4000_0000_0800_0001, &[0xA6, 0xA8, 0xAC]);
        if !ok_api && !ok_krnl {
            stop_session();
            return None;
        }
        let mut name_mut = name.clone();
        let mut log = EVENT_TRACE_LOGFILEW {
            LoggerName: PWSTR(name_mut.as_mut_ptr()),
            ..Default::default()
        };
        log.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        let trace = unsafe { OpenTraceW(&mut log) };
        if trace.Value == u64::MAX {
            stop_session();
            return None;
        }
        if let Ok(mut g) = COUNTS.lock() {
            *g = Some(HashMap::new());
        }
        let t = trace;
        std::thread::Builder::new()
            .name("fps-etw".into())
            .spawn(move || unsafe {
                // Kehrt zurück, wenn die Sitzung beendet wird.
                let _ = ProcessTrace(&[t], None, None);
            })
            .ok()?;
        Some(Fps {
            trace,
            last: (Instant::now(), HashMap::new()),
        })
    }

    /// Bilder/s des Programms im Vordergrund seit dem letzten Aufruf. 0, wenn es keine Bilder
    /// abgibt (z. B. der Desktop).
    pub fn read(&mut self) -> Option<f64> {
        let now = Instant::now();
        let counts = COUNTS.lock().ok()?.clone().unwrap_or_default();
        let dt = now.duration_since(self.last.0).as_secs_f64();
        let prev = std::mem::replace(&mut self.last, (now, counts));
        if dt < 0.2 {
            self.last = prev;
            return None;
        }
        let pid = foreground_pid()?;
        let (a, k) = self.last.1.get(&pid).copied().unwrap_or_default();
        let (pa, pk) = prev.1.get(&pid).copied().unwrap_or_default();
        let api = a.wrapping_sub(pa);
        let krnl = k.wrapping_sub(pk);
        let n = if api > 0 { api } else { krnl };
        Some((n as f64 / dt).round())
    }
}

impl Drop for Fps {
    fn drop(&mut self) {
        stop_session();
        unsafe {
            let _ = CloseTrace(self.trace);
        }
        if let Ok(mut g) = COUNTS.lock() {
            *g = None;
        }
    }
}

fn foreground_pid() -> Option<u32> {
    let mut pid = 0u32;
    unsafe {
        let w = GetForegroundWindow();
        if w.is_invalid() {
            return None;
        }
        GetWindowThreadProcessId(w, Some(&mut pid));
    }
    (pid != 0).then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_layout() {
        assert_eq!(id_filter(&[42]), [1, 0, 1, 0, 42, 0]);
        assert_eq!(id_filter(&[0xA6, 0xA8]), [1, 0, 2, 0, 0xA6, 0, 0xA8, 0]);
    }

    #[test]
    fn properties_hold_the_name() {
        let b = properties();
        assert!(b.len() * 8 >= size_of::<EVENT_TRACE_PROPERTIES>() + 2 * (SESSION.len() + 1));
    }
}
