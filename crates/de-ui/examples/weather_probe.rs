// SPDX-License-Identifier: GPL-3.0-or-later
//! Probe: Local search and weather for a search text; only reports whether Windows provides a
//! location.
//! `cargo run -p de-ui --example weather_probe -- Berlin`
fn main() {
    let q = std::env::args().nth(1).unwrap_or_else(|| "Berlin".into());
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    println!(
        "Windows location available: {}",
        de_ui::weather::locate().is_some()
    );
    let places = de_ui::weather::search(&q, true).expect("Search");
    for p in &places {
        println!("{} ({:.2}, {:.2})", p.name, p.lat, p.lon);
    }
    if let Some(p) = places.first() {
        let w = de_ui::weather::fetch(p).expect("Weather");
        de_sensors::weather::set(Some(w.clone()));
        println!("{w:?}");
        println!("{:?}", de_sensors::weather::text("weather.text", true));
    }
}
