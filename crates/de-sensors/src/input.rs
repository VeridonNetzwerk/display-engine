// SPDX-License-Identifier: GPL-3.0-or-later
//! Eingaben pro Minute (`input.apm`): gedrückte Tasten und Maustasten, wie „APM“ bei TURZX.
//!
//! Zählt nur, *dass* etwas gedrückt wurde. Welche Taste, wird nicht gespeichert (nur, ob sie
//! gerade unten ist, damit gehaltene Tasten nicht mehrfach zählen). Die Hooks laufen nur,
//! solange ein Theme den Wert zeigt, in einem eigenen Thread mit Nachrichtenschleife.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, MSG, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_XBUTTONDOWN,
};

static COUNT: AtomicU64 = AtomicU64::new(0);
/// Tasten, die gerade unten sind (je ein Bit pro virtueller Taste).
static DOWN: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

/// Ob eine Taste neu gedrückt wurde (nicht Wiederholung beim Halten). Merkt den Zustand.
fn key_event(vk: u32, down: bool) -> bool {
    let (w, bit) = ((vk as usize / 64) % 4, 1u64 << (vk % 64));
    if down {
        DOWN[w].fetch_or(bit, Ordering::Relaxed) & bit == 0
    } else {
        DOWN[w].fetch_and(!bit, Ordering::Relaxed);
        false
    }
}

unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: Bei WH_KEYBOARD_LL zeigt lParam auf ein KBDLLHOOKSTRUCT.
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        let msg = w.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if (down || up) && key_event(k.vkCode, down) {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    // SAFETY: Weiterreichen an die nächsten Hooks, wie vorgeschrieben.
    unsafe { CallNextHookEx(None, code, w, l) }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = w.0 as u32;
        if [
            WM_LBUTTONDOWN,
            WM_RBUTTONDOWN,
            WM_MBUTTONDOWN,
            WM_XBUTTONDOWN,
        ]
        .contains(&msg)
        {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    // SAFETY: wie oben.
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Laufende Zählung. Beim Verwerfen werden die Hooks entfernt.
pub struct Apm {
    thread: u32,
    samples: VecDeque<(Instant, u64)>,
}

impl Apm {
    pub fn start() -> Option<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("de-apm".into())
            .spawn(move || {
                // SAFETY: Hooks dieses Threads; die Rückrufe sind `extern "system"` und
                // tun nichts außer zählen.
                let hooks: Vec<HHOOK> = unsafe {
                    [
                        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0),
                        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0),
                    ]
                }
                .into_iter()
                .flatten()
                .collect();
                // SAFETY: Ohne Argumente.
                let id = unsafe { GetCurrentThreadId() };
                let _ = tx.send((!hooks.is_empty()).then_some(id));
                let mut m = MSG::default();
                // SAFETY: Nachrichtenschleife dieses Threads; endet mit WM_QUIT.
                unsafe {
                    while GetMessageW(&mut m, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    for h in hooks {
                        let _ = UnhookWindowsHookEx(h);
                    }
                }
            })
            .ok()?;
        let thread = rx.recv_timeout(Duration::from_secs(2)).ok()??;
        Some(Self {
            thread,
            samples: VecDeque::new(),
        })
    }

    /// Eingaben pro Minute über die letzten 60 s (hochgerechnet, solange weniger Zeit
    /// vergangen ist; in den ersten 5 s noch kein Wert).
    pub fn read(&mut self) -> Option<f64> {
        let now = Instant::now();
        self.samples.push_back((now, COUNT.load(Ordering::Relaxed)));
        while self
            .samples
            .front()
            .is_some_and(|(t, _)| now - *t > Duration::from_secs(60))
        {
            self.samples.pop_front();
        }
        apm(
            self.samples.front().copied(),
            (now, COUNT.load(Ordering::Relaxed)),
        )
    }
}

fn apm(first: Option<(Instant, u64)>, last: (Instant, u64)) -> Option<f64> {
    let (t0, c0) = first?;
    let secs = (last.0 - t0).as_secs_f64();
    if secs < 5.0 {
        return None;
    }
    Some(((last.1 - c0) as f64 * 60.0 / secs).round())
}

impl Drop for Apm {
    fn drop(&mut self) {
        // SAFETY: Beendet die Nachrichtenschleife des eigenen Threads.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_keys_count_once() {
        assert!(key_event(0x41, true));
        assert!(!key_event(0x41, true));
        assert!(!key_event(0x41, false));
        assert!(key_event(0x41, true));
        key_event(0x41, false);
    }

    #[test]
    fn rate_is_per_minute() {
        let t = Instant::now();
        assert_eq!(apm(Some((t, 0)), (t + Duration::from_secs(2), 9)), None);
        assert_eq!(
            apm(Some((t, 10)), (t + Duration::from_secs(30), 110)),
            Some(200.0)
        );
    }
}
