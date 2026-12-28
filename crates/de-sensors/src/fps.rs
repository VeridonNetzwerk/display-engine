// SPDX-License-Identifier: GPL-3.0-or-later
//! Frames per second of the program in the foreground (game FPS), via Windows events (ETW).
//!
//! The "Present" calls with which a program outputs a finished frame are counted – the same events
//! that PresentMon (MIT license, Intel) evaluates:
//! - `Microsoft-Windows-DXGI` event 42 (Present_Start): Direct3D 10/11/12.
//! - `Microsoft-Windows-D3D9` event 1 (Present_Start): Direct3D 9.
//! - `Microsoft-Windows-DxgKrnl` events 0xA6 (Blit), 0xA8 (Flip), 0xAC (PresentHistory):
//!   fallback for programs that report neither of the two above (Vulkan, OpenGL). Only used
//!   if a process has no DXGI-/D3D9 events, so that nothing is counted twice.
//!
//! The session runs only as long as a theme `game.fps` is displayed, and filters on these event
//! numbers already in the kernel. It requires admin rights (or the group "Performance Log Users").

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

/// Counters per process: (DXGI/D3D9, DxgKrnl).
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

/// Buffer for `EVENT_TRACE_PROPERTIES` with room for the session name behind it.
fn properties() -> Vec<u64> {
    let size = size_of::<EVENT_TRACE_PROPERTIES>() + 2 * (SESSION.len() + 1);
    let mut buf = vec![0u64; size.div_ceil(8)];
    let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    unsafe {
        (*p).Wnode.BufferSize = size as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1; // QPC timestamp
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

/// Filter "only these event numbers" (`EVENT_FILTER_EVENT_ID`), as bytes.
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

/// Running session. It is stopped when deleted.
pub struct Fps {
    trace: PROCESSTRACE_HANDLE,
    last: (Instant, HashMap<u32, (u32, u32)>),
}

// The handles are just numbers; the read thread belongs to the session.
unsafe impl Send for Fps {}

impl Fps {
    /// Starts the session. `None` without rights.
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
            // Left over from a crashed run.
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
                // Returns when the session is stopped.
                let _ = ProcessTrace(&[t], None, None);
            })
            .ok()?;
        Some(Fps {
            trace,
            last: (Instant::now(), HashMap::new()),
        })
    }

    /// Frames per second of the program in the foreground since the last call. 0 if it outputs no
    /// frames (e. g. the desktop).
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
