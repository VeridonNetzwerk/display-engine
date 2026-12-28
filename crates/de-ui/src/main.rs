// SPDX-License-Identifier: GPL-3.0-or-later
//! Display Engine – window and info area.
//!
//! - `--tray`: starts without a window (for autostart).
//! - `--virtual-only` (or `DISPLAY_ENGINE_VIRTUAL_ONLY=1`): virtual displays only, no
//!   USB access (for trying it out).
//! - `--page library|editor|converter|devices|settings`: opens this page directly.
//! - a foreign theme file (`.turtheme`, `.data`, `theme.yaml`): opens it in the converter.
//!
//! `de.exe` controls the running program via a named pipe (see `de_core::ipc`).

// Never a console window, not even in the debug build.
#![windows_subsystem = "windows"]

mod app;
mod ask;
mod converter;
mod crash;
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
use de_core::profiles::Profiles;
use de_core::settings::Settings;
use de_ui::backend::UsbBackend;
use de_ui::engine::Engine;
use de_ui::i18n;

fn main() {
    // Browser helper without admin rights (see de_media::web_helper): no window, no lock.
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
    // Restore windows still docked after a crash.
    de_media::dock::restore_all();
    let args: Vec<String> = std::env::args().collect();
    let start_hidden = args.iter().any(|a| a == "--tray");
    // Also via the environment, so that a program started by de.exe leaves USB alone.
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
    if let Some(d) = &dir {
        crash::install(d.clone());
    }
    let first_start = dir.as_ref().is_some_and(|d| !Settings::file(d).exists());
    let (mut settings, library, consent, profiles) = match &dir {
        Some(d) => (
            Settings::load(d).value,
            without_foregrounds(Library::load(d).value),
            Consent::load(d).value,
            Profiles::load(d).value,
        ),
        None => Default::default(),
    };
    // On first start, the language from Windows, if it is translated (otherwise English).
    if first_start {
        let sys = de_core::settings::Language::of_system();
        settings.language = if i18n::available().contains(&sys) {
            sys
        } else {
            de_core::settings::Language::En
        };
    }
    i18n::set(settings.language);

    // Create the event loop in the main thread before other threads send events. Otherwise early
    // messages (e.g. the first device list) are lost.
    if let Err(e) = slint::BackendSelector::new().select() {
        eprintln!("Oberfläche lässt sich nicht starten: {e}");
        return;
    }

    // Before the first window: set the size of the interface.

    let (engine_tx, engine_rx) = std::sync::mpsc::channel();
    let render = workers::spawn_render(|d| app::post(move |a| a.render_done(d)));
    let thumbs = workers::spawn_thumbs(|d| app::post(move |a| a.thumb_done(d)));
    let virtual_models = settings.virtual_list();

    // Set up the state first, so that no event from the threads is lost.
    let mut state = app::App::new(
        dir.clone(),
        settings,
        library,
        engine_tx.clone(),
        render,
        thumbs,
    );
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

    // Commands from de.exe (only this user, only locally).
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
        // Without a window, search for devices less often (opening a window switches back).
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

/// Foregrounds can no longer be selected: none remains invisibly stuck.
fn without_foregrounds(mut library: Library) -> Library {
    for item in &mut library.items {
        item.foreground = None;
    }
    library
}
