// SPDX-License-Identifier: GPL-3.0-or-later
//! Installer und Deinstaller von Display Engine.
//!
//! Dasselbe Programm ist beides: Mit eingebettetem Paket (siehe `build.rs`) installiert es, ohne
//! Paket oder mit `--uninstall` entfernt es. Als `uninstall.exe` liegt es im Programmordner.
//! Aufbau und Aussehen folgen dem Installer von SpeedScan Manager.
//!
//! Debug-Builds mit `DE_SETUP_SANDBOX=<Ordner>` arbeiten nur in diesem Ordner und unter
//! `HKCU\Software\DisplayEngineSetupTest` (Tests und Bildschirmfotos ohne Adminrechte).
// Nie ein Konsolenfenster, auch nicht im Debug-Build.
#![windows_subsystem = "windows"]

mod i18n;
mod install;
mod md;
mod pack;
#[cfg(windows)]
mod sys;

slint::include_modules!();

/// Eingebettete Programmdateien; leer beim Deinstaller.
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

/// README des Projekts für die README-Seite.
static README: &str = include_str!("../../../README.md");

#[cfg(not(windows))]
fn main() {
    eprintln!("Der Installer läuft nur unter Windows.");
}

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(windows)]
mod app {
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use slint::winit_030::{WinitWindowAccessor, winit};
    use slint::{ComponentHandle, ModelRc, VecModel};

    use super::{
        CheckRow, MdBlock, PAYLOAD, README, SetupWindow, Sp, St, T, UninstallWindow, i18n, install,
        md, sys,
    };
    use install::{APP_EXE, DirProblem, Existing, Options, Places};

    /// Gemeinsamer Zustand beider Fenster.
    struct Ctx {
        places: Places,
        dark: Cell<bool>,
        setup: RefCell<Option<SetupWindow>>,
        uninstall: RefCell<Option<UninstallWindow>>,
        self_delete: Arc<AtomicBool>,
    }

    pub fn run() {
        let args: Vec<String> = std::env::args().collect();
        let sandbox = if cfg!(debug_assertions) {
            std::env::var_os("DE_SETUP_SANDBOX").map(PathBuf::from)
        } else {
            None
        };
        let places = match &sandbox {
            Some(r) => Places::sandbox(r, "sandbox"),
            None => Places::system(),
        };
        let uninstall_mode = PAYLOAD.is_empty() || args.iter().any(|a| a == "--uninstall");
        i18n::set(i18n::usable(
            de_core::settings::Language::of_system().index(),
        ));
        let existing = install::existing(&places);
        i18n::set_versions(
            existing.as_ref().map(|e| e.version.as_str()).unwrap_or(""),
            install::VERSION,
        );
        let ctx = Rc::new(Ctx {
            places,
            dark: Cell::new(sys::system_dark()),
            setup: RefCell::new(None),
            uninstall: RefCell::new(None),
            self_delete: Arc::new(AtomicBool::new(false)),
        });

        if uninstall_mode {
            open_uninstall(&ctx, existing.map(|e| e.dir));
        } else {
            open_setup(&ctx, existing);
        }
        if let Err(e) = slint::run_event_loop_until_quit() {
            eprintln!("Ereignisschleife beendet: {e}");
        }
    }

    // ------------------------------------------------------------------ gemeinsame Teile

    /// Übersetzung, Farben, Titelleiste und Links für ein Fenster.
    macro_rules! wire_globals {
        ($ui:expr, $ctx:expr) => {{
            let ui = $ui;
            ui.global::<T>().on_tr(|k, _| i18n::tr(&k).into());
            let st = ui.global::<St>();
            st.set_version(install::VERSION.into());
            st.set_sandbox($ctx.places.sandbox.is_some());
            st.set_lang(i18n::current() as i32);
            st.set_langs(slint::ModelRc::new(slint::VecModel::from(
                i18n::available()
                    .into_iter()
                    .map(|i| i as i32)
                    .collect::<Vec<_>>(),
            )));
            ui.global::<Sp>().set_dark($ctx.dark.get());
            let w = ui.as_weak();
            st.on_drag(move || {
                if let Some(u) = w.upgrade() {
                    u.window().with_winit_window(|win: &winit::window::Window| {
                        let _ = win.drag_window();
                    });
                }
            });
            let w = ui.as_weak();
            st.on_minimize(move || {
                if let Some(u) = w.upgrade() {
                    u.window().set_minimized(true);
                }
            });
            let c = Rc::downgrade($ctx);
            st.on_set_lang(move |i| {
                i18n::set(i.max(0) as usize);
                if let Some(c) = c.upgrade() {
                    refresh(&c);
                }
            });
            let c = Rc::downgrade($ctx);
            st.on_set_dark(move |d| {
                if let Some(c) = c.upgrade() {
                    c.dark.set(d);
                    refresh(&c);
                }
            });
            st.on_open_url(|u| sys::open_url(&u));
        }};
    }

    macro_rules! refresh_one {
        ($ui:expr, $ctx:expr) => {{
            $ui.global::<St>().set_lang(i18n::current() as i32);
            $ui.global::<Sp>().set_dark($ctx.dark.get());
            let t = $ui.global::<T>();
            t.set_rev(t.get_rev() + 1);
        }};
    }

    /// Sprache und Farben in allen Fenstern übernehmen.
    fn refresh(ctx: &Ctx) {
        if let Some(u) = ctx.setup.borrow().as_ref() {
            refresh_one!(u, ctx);
        }
        if let Some(u) = ctx.uninstall.borrow().as_ref() {
            refresh_one!(u, ctx);
        }
    }

    /// Mittig auf dem Bildschirm, mit runden Ecken (wie `CenterScreen` und `RoundCorners`).
    fn present(win: &slint::Window) {
        let _ = win.show();
        win.with_winit_window(|w: &winit::window::Window| {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = w.window_handle()
                && let RawWindowHandle::Win32(h) = h.as_raw()
            {
                sys::round_corners(h.hwnd.get());
            }
            if let Some(m) = w.current_monitor() {
                let (ms, mp, ws) = (m.size(), m.position(), w.outer_size());
                w.set_outer_position(winit::dpi::PhysicalPosition::new(
                    mp.x + (ms.width as i32 - ws.width as i32) / 2,
                    mp.y + (ms.height as i32 - ws.height as i32) / 2,
                ));
            }
        });
    }

    fn quit() {
        let _ = slint::quit_event_loop();
    }

    fn rows(r: Vec<CheckRow>) -> ModelRc<CheckRow> {
        ModelRc::new(VecModel::from(r))
    }

    fn row(key: &str, detail: String, state: i32) -> CheckRow {
        CheckRow {
            title: i18n::tr(key).into(),
            detail: detail.into(),
            state,
        }
    }

    /// Zeile für den Treiber PawnIO (keine in der Testumgebung).
    fn pawnio_row(r: Option<install::Pawnio>) -> Option<CheckRow> {
        use install::Pawnio;
        Some(match r? {
            Pawnio::Present(v) => row("row.pawnio_present", v, 0),
            Pawnio::Installed { reboot } => row(
                "row.pawnio_installed",
                if reboot {
                    i18n::tr("row.pawnio_reboot")
                } else {
                    String::new()
                },
                0,
            ),
            Pawnio::Failed(e) => row(
                "row.pawnio_failed",
                format!("{e}. {}", i18n::tr("row.pawnio_failed_detail")),
                1,
            ),
            Pawnio::NotWanted => row("row.no_pawnio", i18n::tr("row.no_pawnio_detail"), 1),
            Pawnio::Skipped => return None,
        })
    }

    fn version_tuple(v: &str) -> (u32, u32, u32) {
        let mut n = v
            .split(['.', '-', '+'])
            .map(|x| x.parse::<u32>().unwrap_or(0));
        (
            n.next().unwrap_or(0),
            n.next().unwrap_or(0),
            n.next().unwrap_or(0),
        )
    }

    fn dir_problem(p: DirProblem) -> &'static str {
        match p {
            DirProblem::Relative => "err.relative",
            DirProblem::Protected => "err.protected",
            DirProblem::NotDir => "err.notdir",
            DirProblem::NotEmpty => "err.notempty",
        }
    }

    type Report<'a> = &'a mut dyn FnMut(f32, &'static str, &str);

    /// Beendet laufende Programme aus `dir`: erst bitten, nach 10 s hart.
    fn stop_running(dir: &Path, report: Report) -> Result<(), String> {
        report(0.02, "p.stop", "");
        let pids = sys::processes_in(dir);
        sys::ask_app_to_quit();
        let left = sys::wait_exit(&pids, Duration::from_secs(10));
        sys::terminate(&left);
        // Kurz warten, bis Windows die Dateien freigibt.
        std::thread::sleep(Duration::from_millis(400));
        if sys::processes_in(dir).is_empty() {
            Ok(())
        } else {
            Err(i18n::tr("err.still_running"))
        }
    }

    /// Arbeit in einem eigenen Thread; Fortschritt und Ergebnis kommen im Oberflächen-Thread an.
    fn spawn(
        job: impl FnOnce(Report) -> Result<bool, String> + Send + 'static,
        progress: impl Fn(f32, String) + Send + 'static,
        done: impl FnOnce(Result<bool, String>) + Send + 'static,
    ) {
        std::thread::Builder::new()
            .name("setup".into())
            .spawn(move || {
                sys::com_init();
                let mut report = |f: f32, key: &'static str, extra: &str| {
                    let text = if extra.is_empty() {
                        i18n::tr(key)
                    } else {
                        format!("{} {extra}", i18n::tr(key))
                    };
                    progress(f, text);
                };
                let r = job(&mut report);
                done(r);
            })
            .expect("Thread");
    }

    // ------------------------------------------------------------------ Installer

    fn open_setup(ctx: &Rc<Ctx>, existing: Option<Existing>) {
        let ui = match SetupWindow::new() {
            Ok(u) => u,
            Err(e) => {
                eprintln!("Oberfläche lässt sich nicht starten: {e}");
                return quit();
            }
        };
        wire_globals!(&ui, ctx);
        let places = &ctx.places;
        let blocks: Vec<MdBlock> = md::parse(README)
            .into_iter()
            .map(|b| MdBlock {
                kind: b.kind,
                text: b.text.into(),
                indent: b.indent,
            })
            .collect();
        ui.set_readme(ModelRc::new(VecModel::from(blocks)));
        match &existing {
            Some(e) => {
                ui.set_has_existing(true);
                ui.set_existing_version(e.version.clone().into());
                let (old, new) = (version_tuple(&e.version), version_tuple(install::VERSION));
                ui.set_existing_kind(match old.cmp(&new) {
                    std::cmp::Ordering::Less => 0,
                    std::cmp::Ordering::Equal => 1,
                    std::cmp::Ordering::Greater => 2,
                });
                ui.set_dir(e.dir.display().to_string().into());
                ui.set_desktop(places.desktop_link().exists());
                ui.set_start_menu(places.programs_link().exists());
                ui.set_autostart(match &places.sandbox {
                    Some(r) => r.join("autostart.txt").exists(),
                    None => de_core::autostart::is_enabled(),
                });
            }
            None => ui.set_dir(places.default_dir.display().to_string().into()),
        }

        ui.on_browse({
            let w = ui.as_weak();
            move || {
                let Some(ui) = w.upgrade() else { return };
                let cur = PathBuf::from(ui.get_dir().as_str());
                let start = cur
                    .ancestors()
                    .find(|p| p.is_dir())
                    .map(Path::to_path_buf)
                    .unwrap_or_default();
                if let Some(mut f) = rfd::FileDialog::new().set_directory(start).pick_folder() {
                    if f.file_name().and_then(|n| n.to_str()) != Some(install::PRODUCT) {
                        f.push(install::PRODUCT);
                    }
                    ui.set_dir(f.display().to_string().into());
                    ui.set_error("".into());
                }
            }
        });
        ui.on_begin({
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move || {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                ui.set_error("".into());
                let dir = PathBuf::from(ui.get_dir().trim());
                if let Err(p) = install::check_dir(&dir, &c.places) {
                    ui.set_error(i18n::tr(dir_problem(p)).into());
                    return;
                }
                if !sys::processes_in(&dir).is_empty() {
                    ui.set_ask_running(true);
                    return;
                }
                install_work(&ui, &c, false);
            }
        });
        ui.on_running_answer({
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move |ok| {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                ui.set_ask_running(false);
                if ok {
                    install_work(&ui, &c, true);
                }
            }
        });
        ui.on_uninstall_existing({
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move || {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                let dir = install::existing(&c.places).map(|e| e.dir);
                let _ = ui.hide();
                open_uninstall(&c, dir);
            }
        });
        ui.on_finish({
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move || {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                let dir = PathBuf::from(ui.get_dir().trim());
                if !(ui.get_launch() && c.places.sandbox.is_none()) {
                    quit();
                    return;
                }
                // Starten im Hintergrund: Prüft ein Virenscanner die neue Datei, hängt der
                // Aufruf manchmal lange. Das Fenster bleibt dabei bedienbar und schließt,
                // sobald das Programm gestartet ist.
                ui.set_starting(true);
                let started =
                    std::thread::Builder::new()
                        .name("app-start".into())
                        .spawn(move || {
                            let _ = std::process::Command::new(dir.join(APP_EXE))
                                .current_dir(&dir)
                                .spawn();
                            let _ = slint::invoke_from_event_loop(quit);
                        });
                if started.is_err() {
                    quit();
                }
            }
        });
        let close = {
            let w = ui.as_weak();
            move || {
                let Some(u) = w.upgrade() else { return };
                if u.get_starting() {
                    // Erst beenden, wenn das Programm gestartet ist; bis dahin nur ausblenden.
                    let _ = u.hide();
                } else if u.get_stage() != 1 {
                    quit();
                }
            }
        };
        ui.on_quit(close.clone());
        ui.window().on_close_requested(move || {
            close();
            slint::CloseRequestResponse::KeepWindowShown
        });

        present(ui.window());
        *ctx.setup.borrow_mut() = Some(ui);
    }

    fn install_work(ui: &SetupWindow, ctx: &Ctx, stop_first: bool) {
        ui.set_stage(1);
        ui.set_progress(0.0);
        let opts = Options {
            dir: PathBuf::from(ui.get_dir().trim()),
            desktop: ui.get_desktop(),
            start_menu: ui.get_start_menu(),
            autostart: ui.get_autostart(),
            pawnio: ui.get_pawnio(),
        };
        let places = ctx.places.clone();
        let o = opts.clone();
        let pawnio = std::sync::Arc::new(std::sync::Mutex::new(None));
        let pawnio_out = pawnio.clone();
        let wp = ui.as_weak();
        let wd = ui.as_weak();
        spawn(
            move |report| {
                if stop_first {
                    stop_running(&o.dir, report)?;
                }
                install::install(PAYLOAD, &o, &places, report).map(|r| {
                    *pawnio_out.lock().unwrap() = Some(r);
                    false
                })
            },
            move |f, text| {
                let _ = wp.upgrade_in_event_loop(move |ui| {
                    ui.set_progress(f);
                    ui.set_status(text.into());
                });
            },
            move |r| {
                let _ = wd.upgrade_in_event_loop(move |ui| match r {
                    Ok(_) => {
                        let on = |b: bool, yes: &str, no: &str, detail: String| {
                            row(
                                if b { yes } else { no },
                                if b { detail } else { String::new() },
                                if b { 0 } else { 2 },
                            )
                        };
                        ui.set_done_rows(rows(
                            vec![
                                row("row.installed", opts.dir.display().to_string(), 0),
                                on(opts.desktop, "row.desktop", "row.no_desktop", String::new()),
                                on(
                                    opts.start_menu,
                                    "row.startmenu",
                                    "row.no_startmenu",
                                    String::new(),
                                ),
                                on(
                                    opts.autostart,
                                    "row.autostart",
                                    "row.no_autostart",
                                    i18n::tr("row.autostart_detail"),
                                ),
                            ]
                            .into_iter()
                            .chain(pawnio_row(pawnio.lock().unwrap().take()))
                            .collect(),
                        ));
                        ui.set_stage(2);
                    }
                    Err(e) => {
                        ui.set_stage(0);
                        ui.set_error(format!("{} {e}", i18n::tr("err.failed")).into());
                    }
                });
            },
        );
    }

    // ------------------------------------------------------------------ Deinstaller

    fn open_uninstall(ctx: &Rc<Ctx>, dir: Option<PathBuf>) {
        if let Some(u) = ctx.uninstall.borrow().as_ref() {
            present(u.window());
            return;
        }
        let ui = match UninstallWindow::new() {
            Ok(u) => u,
            Err(e) => {
                eprintln!("Oberfläche lässt sich nicht starten: {e}");
                return quit();
            }
        };
        wire_globals!(&ui, ctx);
        // Ohne Registrierung: der Ordner, in dem dieser Deinstaller liegt.
        let dir = dir.or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(Path::to_path_buf))
                .filter(|d| d.join(APP_EXE).is_file())
        });
        match dir {
            Some(d) => ui.set_dir(d.display().to_string().into()),
            None => ui.set_error(i18n::tr("err.not_installed").into()),
        }

        ui.on_begin({
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move || {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                ui.set_error("".into());
                let dir = PathBuf::from(ui.get_dir().as_str());
                if !dir.join(APP_EXE).is_file() {
                    ui.set_error(i18n::tr("err.not_installed").into());
                    return;
                }
                if !sys::processes_in(&dir).is_empty() {
                    ui.set_ask_running(true);
                    return;
                }
                uninstall_work(&ui, &c, false);
            }
        });
        ui.on_running_answer({
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move |ok| {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                ui.set_ask_running(false);
                if ok {
                    uninstall_work(&ui, &c, true);
                }
            }
        });
        let finish = {
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move || {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                if c.self_delete.load(Ordering::Relaxed)
                    && let Ok(me) = std::env::current_exe()
                {
                    sys::delete_self_later(&me, Path::new(ui.get_dir().as_str()));
                }
                quit();
            }
        };
        ui.on_finish(finish.clone());
        let close = {
            let w = ui.as_weak();
            let c = Rc::downgrade(ctx);
            move || {
                let (Some(ui), Some(c)) = (w.upgrade(), c.upgrade()) else {
                    return;
                };
                match ui.get_stage() {
                    1 => {}
                    2 => finish(),
                    _ => {
                        // Aus dem Installer geöffnet: zurück dorthin.
                        if let Some(s) = c.setup.borrow().as_ref() {
                            let _ = ui.hide();
                            present(s.window());
                        } else {
                            quit();
                        }
                    }
                }
            }
        };
        ui.on_quit(close.clone());
        ui.window().on_close_requested(move || {
            close();
            slint::CloseRequestResponse::KeepWindowShown
        });

        present(ui.window());
        *ctx.uninstall.borrow_mut() = Some(ui);
    }

    fn uninstall_work(ui: &UninstallWindow, ctx: &Ctx, stop_first: bool) {
        ui.set_stage(1);
        ui.set_progress(0.0);
        let dir = PathBuf::from(ui.get_dir().as_str());
        let remove = ui.get_remove_data();
        let places = ctx.places.clone();
        let sd = ctx.self_delete.clone();
        let wp = ui.as_weak();
        let wd = ui.as_weak();
        spawn(
            move |report| {
                if stop_first {
                    stop_running(&dir, report)?;
                }
                let r = install::uninstall(&dir, !remove, &places, report);
                if let Ok(v) = r {
                    sd.store(v, Ordering::Relaxed);
                }
                r
            },
            move |f, text| {
                let _ = wp.upgrade_in_event_loop(move |ui| {
                    ui.set_progress(f);
                    ui.set_status(text.into());
                });
            },
            move |r| {
                let _ = wd.upgrade_in_event_loop(move |ui| match r {
                    Ok(_) => {
                        ui.set_done_rows(rows(vec![
                            row("row.files_removed", String::new(), 0),
                            row("row.links_removed", String::new(), 0),
                            row("row.autostart_removed", String::new(), 0),
                            if remove {
                                row("row.data_removed", String::new(), 0)
                            } else {
                                row("row.data_kept", i18n::tr("row.data_kept_detail"), 2)
                            },
                        ]));
                        ui.set_stage(2);
                    }
                    Err(e) => {
                        ui.set_stage(0);
                        ui.set_error(format!("{} {e}", i18n::tr("err.failed")).into());
                    }
                });
            },
        );
    }
}

/// Bilder des Installer-Fensters ohne Bildschirm (Software-Renderer), nur zum Prüfen des
/// Layouts. Führt nichts aus und installiert nichts.
///
/// `DE_SNAPSHOT_DIR=… cargo test -p de-setup snapshot -- --ignored` schreibt `setup-*.ppm`.
#[cfg(all(test, windows))]
mod snapshot {
    use super::{SetupWindow, Sp, T, i18n};
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, WindowAdapter};
    use slint::{ComponentHandle, Rgb8Pixel};
    use std::rc::Rc;

    struct Offscreen(Rc<MinimalSoftwareWindow>);

    impl Platform for Offscreen {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(self.0.clone())
        }
    }

    fn grab(win: &MinimalSoftwareWindow, size: (u32, u32), path: &std::path::Path) {
        slint::platform::update_timers_and_animations();
        std::thread::sleep(std::time::Duration::from_millis(300));
        slint::platform::update_timers_and_animations();
        win.request_redraw();
        let mut buf = vec![Rgb8Pixel::default(); (size.0 * size.1) as usize];
        win.draw_if_needed(|r| {
            r.render(&mut buf, size.0 as usize);
        });
        let mut out = format!("P6\n{} {}\n255\n", size.0, size.1).into_bytes();
        out.extend(buf.iter().flat_map(|p| [p.r, p.g, p.b]));
        std::fs::write(path, out).expect("Bild schreiben");
    }

    #[test]
    #[ignore = "schreibt Bilder; nur von Hand"]
    fn snapshot_setup() {
        let Ok(dir) = std::env::var("DE_SNAPSHOT_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let size = (800, 560);
        let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Offscreen(win.clone()))).expect("Plattform");
        let ui = SetupWindow::new().expect("Fenster");
        ui.global::<T>().on_tr(|k, _| i18n::tr(&k).into());
        let blocks: Vec<super::MdBlock> = super::md::parse(super::README)
            .into_iter()
            .map(|b| super::MdBlock {
                kind: b.kind,
                text: b.text.into(),
                indent: b.indent,
            })
            .collect();
        ui.set_readme(slint::ModelRc::new(slint::VecModel::from(blocks)));
        ui.set_dir("C:\\Program Files\\Display Engine".into());
        win.set_size(slint::PhysicalSize::new(size.0, size.1));
        ui.show().expect("anzeigen");
        for dark in [true, false] {
            ui.global::<Sp>().set_dark(dark);
            let tag = if dark { "dark" } else { "light" };
            ui.set_stage(0);
            grab(&win, size, &dir.join(format!("setup-{tag}.ppm")));
            ui.set_stage(1);
            ui.set_progress(0.6);
            ui.set_status("Dateien kopieren …".into());
            grab(&win, size, &dir.join(format!("setup-{tag}-run.ppm")));
            ui.set_stage(0);
            ui.set_nav(1);
            grab(&win, size, &dir.join(format!("setup-{tag}-readme.ppm")));
            ui.set_nav(0);
        }
    }
}
