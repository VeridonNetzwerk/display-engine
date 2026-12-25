// SPDX-License-Identifier: GPL-3.0-or-later
//! Größe der Oberfläche: ein Faktor auf die Skalierung von Windows, damit alles gleichmäßig
//! wächst (Schrift, Abstände, Knöpfe). Er wird nur so groß, dass das Fenster noch auf den
//! Bildschirm passt.

use slint::ComponentHandle;

use crate::AppWindow;

const SIZES: [u16; 3] = [100, 125, 150];
/// Bevorzugte Fenstergröße (app.slint) in logischen Pixeln.
const WINDOW: (f32, f32) = (1320.0, 860.0);

pub fn index(percent: u16) -> i32 {
    SIZES.iter().position(|s| *s >= percent).unwrap_or(2) as i32
}

pub fn percent(index: i32) -> u16 {
    SIZES[index.clamp(0, 2) as usize]
}

/// Skalierungsfaktor aus Windows-Skalierung, Wunschgröße und Bildschirm.
fn factor(dpi: f32, percent: u16, screen: (f32, f32)) -> f32 {
    let system = dpi / 96.0;
    let fit =
        (screen.0 / (WINDOW.0 * system)).min((screen.1 - 48.0 * system) / (WINDOW.1 * system));
    system * (f32::from(percent) / 100.0).min(fit).max(1.0)
}

#[cfg(windows)]
fn current(percent: u16) -> Option<f32> {
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: reine Abfragen ohne Zeiger.
    let (dpi, w, h) = unsafe {
        (
            GetDpiForSystem(),
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    };
    (dpi > 0 && w > 0 && h > 0).then(|| factor(dpi as f32, percent, (w as f32, h as f32)))
}

#[cfg(not(windows))]
fn current(_percent: u16) -> Option<f32> {
    None
}

/// Vor dem ersten Fenster aufrufen (Slint liest die Variable nur einmal).
pub fn init(percent: u16) {
    if std::env::var_os("SLINT_SCALE_FACTOR").is_none()
        && let Some(f) = current(percent)
    {
        // SAFETY: beim Start, bevor die Arbeits-Threads laufen.
        unsafe { std::env::set_var("SLINT_SCALE_FACTOR", f.to_string()) };
    }
}

/// Änderung im laufenden Programm sofort übernehmen.
pub fn apply(w: &AppWindow, percent: u16) {
    if let Some(f) = current(percent) {
        w.window()
            .dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: f });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_only_as_far_as_the_screen_allows() {
        assert_eq!(factor(96.0, 125, (2560.0, 1440.0)), 1.25);
        let full_hd = factor(96.0, 150, (1920.0, 1080.0));
        assert!(full_hd > 1.15 && full_hd < 1.25, "{full_hd}");
        // Nie kleiner als Windows selbst.
        assert_eq!(factor(144.0, 125, (1920.0, 1080.0)), 1.5);
        assert_eq!((index(125), percent(2), index(100)), (1, 150, 0));
    }
}
