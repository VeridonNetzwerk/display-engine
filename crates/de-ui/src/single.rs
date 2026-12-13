// SPDX-License-Identifier: GPL-3.0-or-later
//! Nur eine laufende Instanz. Ein zweiter Start bittet die erste, ihr Fenster zu zeigen.
//!
//! Über ein zweites benanntes Ereignis (`Local\DisplayEngine.Beenden`) bittet der Installer das
//! laufende Programm, sich sauber zu beenden, bevor er die Dateien ersetzt.

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject,
    };
    use windows::core::HSTRING;

    /// Namen für Sperre, Weck- und Beenden-Ereignis. Debug-Builds mit nur virtuellen Displays bekommen
    /// eigene Namen, damit man sie neben dem echten Programm testen kann (sie greifen auf kein
    /// Gerät zu).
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
    // SAFETY: Das Handle wird nur gehalten, nie benutzt.
    unsafe impl Send for Guard {}

    /// `Some`, wenn dies die erste Instanz ist. Sonst wurde die andere geweckt.
    pub fn acquire(
        on_show: impl Fn() + Send + 'static,
        on_quit: impl Fn() + Send + 'static,
    ) -> Option<Guard> {
        // SAFETY: Einfache Win32-Aufrufe mit konstanten Namen.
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
                    // Nur auf ein echtes Signal reagieren; schlägt das Warten fehl, endet der
                    // Thread, statt in einer Schleife ohne Pause zu kreisen.
                    while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
                        on_show();
                    }
                })
                .ok()?;
            // Ohne Beenden-Ereignis läuft das Programm trotzdem; der Installer fragt dann nach.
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
