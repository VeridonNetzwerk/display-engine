// SPDX-License-Identifier: GPL-3.0-or-later
//! Display Engine – Fenster und Infobereich.
//!
//! - `--tray`: startet ohne Fenster (für den Autostart).
//! - `--virtual-only` (oder `DISPLAY_ENGINE_VIRTUAL_ONLY=1`): nur virtuelle Displays, kein
//!   USB-Zugriff (zum Ausprobieren).
//! - `--page bibliothek|editor|konverter|geraete|einstellungen`: öffnet direkt diese Seite.
//! - eine fremde Theme-Datei (`.turtheme`, `.data`, `theme.yaml`): öffnet sie im Konverter.
//!
//! `de.exe` steuert das laufende Programm über eine Named Pipe (siehe `de_core::ipc`).

// Nie ein Konsolenfenster, auch nicht im Debug-Build.
#![windows_subsystem = "windows"]

mod app;
mod ask;
mod converter;
mod editor;
mod scene;
mod single;
#[cfg(test)]
mod snapshot;
mod tray;
mod workers;

slint::include_modules!();

use de_core::consent::Consent;
use de_core::library::Library;
use de_core::paths;
use de_core::playlists::Playlists;
use de_core::profiles::Profiles;
use de_core::settings::Settings;
use de_ui::backend::UsbBackend;
use de_ui::engine::Engine;
use de_ui::i18n;

fn main() {
    // Browser-Helfer ohne Adminrechte (siehe de_media::web_helper): kein Fenster, keine Sperre.
    #[cfg(windows)]
    {
        let a: Vec<String> = std::env::args().collect();
        if let Some(i) = a.iter().position(|x| x == "--web-helper") {
            let pipe = a.get(i + 1).map(String::as_str).unwrap_or("");
            std::process::exit(de_media::web_helper::helper_main(pipe));
        }
    }
    let Some(_instance) = single::acquire(
        || app::post(|a| a.open_window()),
        || {
            let _ = slint::invoke_from_event_loop(|| {
                let _ = slint::quit_event_loop();
            });
        },
    ) else {
        return;
    };
    // Nach einem Absturz noch angedockte Fenster zurücklegen.
    de_media::dock::restore_all();
    let args: Vec<String> = std::env::args().collect();
    let start_hidden = args.iter().any(|a| a == "--tray");
    // Auch über die Umgebung, damit ein von de.exe gestartetes Programm USB in Ruhe lässt.
    let usb = !args.iter().any(|a| a == "--virtual-only")
        && !std::env::var("DISPLAY_ENGINE_VIRTUAL_ONLY")
            .is_ok_and(|v| !matches!(v.trim(), "" | "0" | "false"));
    let page = args
        .iter()
        .position(|a| a == "--page")
        .and_then(|i| args.get(i + 1).cloned());
    let import = args
        .iter()
        .skip(1)
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file() && de_convert::detect(p).is_some());

    let dir = paths::config_dir();
    let first_start = dir.as_ref().is_some_and(|d| !Settings::file(d).exists());
    let (mut settings, library, consent, playlists, profiles) = match &dir {
        Some(d) => (
            Settings::load(d).value,
            without_foregrounds(Library::load(d).value),
            Consent::load(d).value,
            Playlists::load(d).value,
            Profiles::load(d).value,
        ),
        None => Default::default(),
    };
    // Beim ersten Start die Sprache von Windows, wenn sie übersetzt ist (sonst Englisch).
    if first_start {
        let sys = de_core::settings::Language::of_system();
        settings.language = if i18n::available().contains(&sys) {
            sys
        } else {
            de_core::settings::Language::En
        };
    }
    i18n::set(settings.language);

    // Ereignisschleife im Hauptthread anlegen, bevor andere Threads Ereignisse schicken.
    // Sonst gehen frühe Meldungen (z. B. die erste Geräteliste) verloren.
    if let Err(e) = slint::BackendSelector::new().select() {
        eprintln!("Oberfläche lässt sich nicht starten: {e}");
        return;
    }

    // Vor dem ersten Fenster: Größe der Oberfläche festlegen.

    let (engine_tx, engine_rx) = std::sync::mpsc::channel();
    let render = workers::spawn_render(|d| app::post(move |a| a.render_done(d)));
    let thumbs = workers::spawn_thumbs(|d| app::post(move |a| a.thumb_done(d)));
    let virtual_models = settings.virtual_list();

    // Zustand zuerst einrichten, damit kein Ereignis der Threads verloren geht.
    let mut state = app::App::new(
        dir.clone(),
        settings,
        library,
        engine_tx.clone(),
        render,
        thumbs,
    );
    state.playlists = playlists;
    state.profiles = profiles;
    match tray::Tray::create(state.current_brightness()) {
        Ok(t) => state.tray = Some(t),
        Err(e) => eprintln!("Infobereich nicht verfügbar: {e}"),
    }
    app::install(state);
    app::with_app(|a| {
        a.apply_prefs();
        a.discover_restore();
        a.request_all_thumbs();
        a.start_player();
        a.rebuild_tray_profiles();
    });

    // Befehle von de.exe (nur dieser Nutzer, nur lokal).
    #[cfg(windows)]
    if let Err(e) = de_core::ipc::serve(|req| {
        let (tx, rx) = std::sync::mpsc::channel();
        app::post(move |a| {
            let _ = tx.send(a.handle_request(req));
        });
        rx.recv_timeout(std::time::Duration::from_secs(15))
            .unwrap_or_else(|_| de_core::ipc::Response::err("Zeitüberschreitung"))
    }) {
        eprintln!("Befehlskanal nicht verfügbar: {e}");
    }

    let engine = Engine::new(UsbBackend::new(virtual_models, usb), consent, dir);
    std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || engine.run(engine_rx, |ev| app::post(move |a| a.on_engine(ev))))
        .expect("Engine-Thread");
    if start_hidden {
        // Ohne Fenster seltener nach Geräten suchen (Fenster öffnen schaltet zurück).
        let _ = engine_tx.send(de_ui::engine::Cmd::Watch(false));
    }

    if !start_hidden {
        app::with_app(|a| {
            a.open_window();
            if let Some(p) = &page {
                a.open_page(p);
            }
            if let Some(f) = &import {
                a.converter_import(f);
            }
        });
    }

    if let Err(e) = slint::run_event_loop_until_quit() {
        eprintln!("Ereignisschleife beendet: {e}");
    }
    let _ = engine_tx.send(de_ui::engine::Cmd::Quit);
    if let Some(mut a) = app::take() {
        a.save_now();
        a.window = None;
        a.tray = None;
    }
    de_media::dock::shutdown();
}

/// Vordergründe lassen sich nicht mehr wählen: keiner bleibt unsichtbar hängen.
fn without_foregrounds(mut library: Library) -> Library {
    for item in &mut library.items {
        item.foreground = None;
    }
    library
}
