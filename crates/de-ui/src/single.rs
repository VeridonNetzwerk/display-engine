// SPDX-License-Identifier: GPL-3.0-or-later
//! Only one running instance. A second launch asks the first one to show its window.
//!
//! Via a second named event (`Local\DisplayEngine.Shutdown`) the installer asks the running program
//! to exit cleanly before it replaces the files.

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject,
    };
    use windows::core::HSTRING;

    /// Names for the mutex, wake-up and shutdown events. Debug builds with only virtual displays
    /// get their own names so they can be tested alongside the real program (they don't access any
    /// hardware).
    fn names() -> (HSTRING, HSTRING, HSTRING) {
        let test =
            cfg!(debug_assertions) && std::env::var_os("DISPLAY_ENGINE_VIRTUAL_ONLY").is_some();
        let base = if test {
            "DisplayEngine.Test"
        } else {
            "DisplayEngine"
        };
        (
            HSTRING::from(format!("Local\\{base}.Instanz")),
            HSTRING::from(format!("Local\\{base}.Zeigen")),
            HSTRING::from(format!("Local\\{base}.Beenden")),
        )
    }

    pub struct Guard(#[allow(dead_code)] HANDLE);
    // SAFETY: The handle is only held, never used.
    unsafe impl Send for Guard {}

    /// `Some` if this is the first instance. Otherwise the other one was woken up.
    pub fn acquire(
        on_show: impl Fn() + Send + 'static,
        on_quit: impl Fn() + Send + 'static,
    ) -> Option<Guard> {
        // SAFETY: Simple Win32 calls with constant names.
        unsafe {
            let (mutex_name, event_name, quit_name) = names();
            let mutex = CreateMutexW(None, true, &mutex_name).ok()?;
            let first = GetLastError() != ERROR_ALREADY_EXISTS;
            let event = CreateEventW(None, false, false, &event_name).ok()?;
            if !first {
                let _ = SetEvent(event);
                return None;
            }
            let ev = event.0 as usize;
            std::thread::Builder::new()
                .name("instanz".into())
                .spawn(move || {
                    let h = HANDLE(ev as *mut core::ffi::c_void);
                    // Only react to a real signal; if the wait fails, the thread ends instead of
                    // spinning in a loop without pausing.
                    while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
                        on_show();
                    }
                })
                .ok()?;
            // Without the shutdown event the program still runs; the installer then asks.
            if let Ok(quit) = CreateEventW(None, true, false, &quit_name) {
                let q = quit.0 as usize;
                let _ = std::thread::Builder::new()
                    .name("beenden".into())
                    .spawn(move || {
                        WaitForSingleObject(HANDLE(q as *mut core::ffi::c_void), INFINITE);
                        on_quit();
                    });
            }
            Some(Guard(mutex))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Guard;
    pub fn acquire(
        _on_show: impl Fn() + Send + 'static,
        _on_quit: impl Fn() + Send + 'static,
    ) -> Option<Guard> {
        Some(Guard)
    }
}

pub use imp::acquire;
