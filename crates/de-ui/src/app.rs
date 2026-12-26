// SPDX-License-Identifier: GPL-3.0-or-later
//! Steuerung: verbindet Fenster, Engine, Hintergrund-Threads und Tray.
//!
//! Der Zustand lebt hier (nicht im Fenster). So kann das Fenster beim Schließen
//! freigegeben und später neu aufgebaut werden.

use crate::workers::{RenderDone, RenderJob, ThumbDone, ThumbJob, View};
use crate::{
    AppWindow, DeviceCardData, DisplayEntry, NoticeData, T, ThemePropRow, TileData, WindowEntry,
    tray,
};
use de_core::library::{Fit as LibFit, Kind, Library};
use de_core::settings::{Language, Settings};
use de_devices::catalog::{Model, Status};
use de_render::{
    Fit, Placement, Rotation, design_size, design_to_framebuffer, patterns, visible_in_design,
};
use de_ui::anim::{Layers, MediaAnimation, Source};
use de_ui::engine::{Cmd, DeviceState, Event, FailKind};
use de_ui::i18n::{self, Lang, t, tf};
use de_ui::media::LoadError;
use slint::{ComponentHandle, Image, Model as _, ModelRc, SharedString, Timer, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::Duration;

mod color;
mod discover;
mod feed;
mod fork;
pub(crate) mod help;
mod hover;
mod lists;
mod live;
mod multi;
mod prefs;
mod routines;
mod sensors;
mod share;
mod stats;
mod tour;
mod trash;
mod update;
mod vote;
pub use multi::wire as wire_multi;

const MEDIA_EXTENSIONS: [&str; 11] = [
    "png", "jpg", "jpeg", "gif", "mp4", "m4v", "mov", "wmv", "avi", "mkv", "detheme",
];

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Zugriff auf den Zustand (nur im UI-Thread).
pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

pub fn install(app: App) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

pub fn take() -> Option<App> {
    APP.with(|a| a.borrow_mut().take())
}

/// Ruft `f` im UI-Thread auf (aus beliebigen Threads).
pub fn post(f: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        with_app(f);
    });
}

struct Thumb {
    image: Image,
    dims: (u32, u32),
}

#[derive(Clone)]
enum NoticeAction {
    None,
    Retry,
    Rescan,
    GoDevices,
}

#[derive(Clone)]
struct Notice {
    kind: i32,
    title: String,
    title_args: Vec<(String, String)>,
    text: String,
    text_args: Vec<(String, String)>,
    detail: String,
    action_key: String,
    action: NoticeAction,
}

pub struct App {
    pub dir: Option<PathBuf>,
    pub settings: Settings,
    pub library: Library,
    pub window: Option<AppWindow>,
    pub engine: Sender<Cmd>,
    render: Sender<RenderJob>,
    thumbs_tx: Sender<ThumbJob>,
    devices: Vec<DeviceState>,
    vendor_apps: Vec<String>,
    display_keys: Vec<String>,
    user_picked_display: bool,
    tiles: Rc<VecModel<TileData>>,
    /// Mehrfachauswahl in der Bibliothek (Haken auf den Kacheln).
    checked: std::collections::BTreeSet<u64>,
    displays: Rc<VecModel<DisplayEntry>>,
    device_cards: Rc<VecModel<DeviceCardData>>,
    thumbs: HashMap<u64, Thumb>,
    /// Theme → `meta.display` (für welches Display gemacht).
    /// Je Theme: für welches Display gemacht (`meta.display`) und ob aus TURZX umgewandelt.
    theme_meta: RefCell<HashMap<u64, (String, bool)>>,
    discover: discover::State,
    share: share::State,
    calib: Option<color::Calib>,
    missing: HashMap<u64, bool>,
    selected: Option<u64>,
    search: String,
    orient: i32,
    kind_filter: i32,
    fav_only: bool,
    cat_filter: String,
    /// Display, das gerade live den Editor zeigt.
    editor_live: Option<String>,
    /// 0 Name, 1 Hinzugefügt; `sort_desc` dreht die Reihenfolge um.
    sort: i32,
    sort_desc: bool,
    windows: Vec<de_media::window::WindowInfo>,
    preview: Option<Image>,
    render_seq: u64,
    on_display: HashMap<String, u64>,
    /// Bild ist unterwegs zu diesem Display (Schlüssel → Bibliothekseintrag).
    pending_show: HashMap<String, u64>,
    last_attempt: Option<(String, u64)>,
    notice: Option<Notice>,
    toast: String,
    toast_timer: Timer,
    save_timer: Timer,
    restored: std::collections::HashSet<String>,
    pub tray: Option<tray::Tray>,
    pub editor: crate::editor::Editor,
    pub converter: crate::converter::Converter,
    pub playlists: de_core::playlists::Playlists,
    pub profiles: de_core::profiles::Profiles,
    /// Laufende Playlists je Display.
    playing: HashMap<String, multi::Playing>,
    player_timer: Timer,
    /// In der Bibliothek geöffnete Playlist.
    pl_open: Option<u64>,
    /// Zuletzt geprüfte Minute für zeitgesteuerte Profile.
    profile_minute: Option<u32>,
    /// Routinen: letzte Prüfung, und ob gerade Programme abgefragt werden.
    routine_checked: Option<std::time::Instant>,
    routine_busy: bool,
    /// Autostart-Aufgabe vorhanden (`None`: noch nicht abgefragt).
    autostart: Option<bool>,
    /// Laufender Testassistent.
    assist: Option<help::Assist>,
    /// Schritt des Rundgangs (`None`: kein Rundgang).
    tour: tour::Tour,
    /// Einstellungsseite „Sensoren“ und Wetterabruf.
    sensors: sensors::State,
    hover: hover::State,
}

/// Stelle der Sprache in der Auswahl (nur übersetzte Sprachen stehen dort).
fn lang_index(l: Language) -> i32 {
    i18n::available().iter().position(|x| *x == l).unwrap_or(0) as i32
}

fn lang_options() -> ModelRc<SharedString> {
    let v: Vec<SharedString> = i18n::available()
        .into_iter()
        .map(|l| i18n::native_name(l).into())
        .collect();
    ModelRc::new(VecModel::from(v))
}

fn kind_badge(k: Kind) -> String {
    match k {
        Kind::Image => String::new(),
        Kind::Gif => "GIF".into(),
        Kind::Video => t("kind.video"),
        Kind::Slideshow => t("kind.slideshow"),
        Kind::Web => t("kind.web"),
        Kind::Window => t("kind.window"),
        Kind::Theme => t("kind.theme"),
    }
}

fn kind_index(k: Kind) -> i32 {
    match k {
        Kind::Image => 0,
        Kind::Gif => 1,
        Kind::Video => 2,
        Kind::Slideshow => 3,
        Kind::Web => 4,
        Kind::Window => 5,
        Kind::Theme => 6,
    }
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

fn model_label(m: &Model) -> String {
    format!("{} {}", m.vendor, m.name)
}

/// Name eines Geräts; weitere virtuelle Displays gleichen Modells bekommen „#2“ usw.
fn info_label(info: &de_ui::engine::DeviceInfo) -> Option<String> {
    let base = info.model.as_ref().map(model_label)?;
    Some(match info.key.rsplit_once('#') {
        Some((_, n)) if info.is_virtual => format!("{base} #{n}"),
        _ => base,
    })
}

impl App {
    pub fn new(
        dir: Option<PathBuf>,
        settings: Settings,
        library: Library,
        engine: Sender<Cmd>,
        render: Sender<RenderJob>,
        thumbs_tx: Sender<ThumbJob>,
    ) -> Self {
        Self {
            dir,
            settings,
            library,
            window: None,
            engine,
            render,
            thumbs_tx,
            devices: Vec::new(),
            vendor_apps: Vec::new(),
            display_keys: Vec::new(),
            user_picked_display: false,
            tiles: Rc::new(VecModel::default()),
            checked: Default::default(),
            displays: Rc::new(VecModel::default()),
            device_cards: Rc::new(VecModel::default()),
            thumbs: HashMap::new(),
            theme_meta: RefCell::new(HashMap::new()),
            discover: Default::default(),
            share: Default::default(),
            calib: None,
            missing: HashMap::new(),
            selected: None,
            search: String::new(),
            orient: 0,
            kind_filter: 0,
            fav_only: false,
            cat_filter: String::new(),
            editor_live: None,
            sort: 0,
            sort_desc: false,
            windows: Vec::new(),
            preview: None,
            render_seq: 0,
            on_display: HashMap::new(),
            pending_show: HashMap::new(),
            last_attempt: None,
            notice: None,
            toast: String::new(),
            toast_timer: Timer::default(),
            save_timer: Timer::default(),
            restored: Default::default(),
            tray: None,
            editor: Default::default(),
            converter: Default::default(),
            playlists: Default::default(),
            profiles: Default::default(),
            playing: HashMap::new(),
            player_timer: Timer::default(),
            pl_open: None,
            profile_minute: None,
            routine_checked: None,
            routine_busy: false,
            autostart: None,
            assist: None,
            tour: Default::default(),
            sensors: Default::default(),
            hover: Default::default(),
        }
    }

    /// Kachelbild-Auftrag: im eigenen Format, mit dem Farbausgleich des gewählten Displays.
    fn thumb_job(&self, i: &de_core::library::Item) -> ThumbJob {
        let view = (|| {
            let key = self.current_key()?;
            Some(View {
                color: Some(self.fix_for(&key)),
            })
        })();
        ThumbJob {
            item: i.clone(),
            view,
        }
    }

    /// Kachelbild eines Eintrags neu rechnen (nach Änderung der Platzierung).
    fn refresh_thumb(&self, id: u64) {
        if let Some(i) = self.library.get(id) {
            let _ = self.thumbs_tx.send(self.thumb_job(i));
        }
    }

    pub fn request_all_thumbs(&self) {
        for i in &self.library.items {
            let _ = self.thumbs_tx.send(self.thumb_job(i));
        }
    }

    // ------------------------------------------------------------------ Fenster

    pub fn open_window(&mut self) {
        if let Some(w) = &self.window {
            let _ = w.show();
            w.window().set_minimized(false);
            return;
        }
        let _ = self.engine.send(Cmd::Watch(true));
        let w = match AppWindow::new() {
            Ok(w) => w,
            Err(e) => {
                eprintln!("Fenster lässt sich nicht öffnen: {e}");
                return;
            }
        };
        w.global::<T>()
            .on_tr(|key, _rev| SharedString::from(i18n::t(key.as_str())));
        crate::scene::apply(&w);
        w.set_version(env!("CARGO_PKG_VERSION").into());
        w.set_tiles(ModelRc::from(self.tiles.clone()));
        w.global::<crate::Ed>().set_live(self.editor_live.is_some());
        w.set_displays(ModelRc::from(self.displays.clone()));
        w.set_devices(ModelRc::from(self.device_cards.clone()));
        w.set_language_options(lang_options());
        w.set_language(lang_index(self.settings.language));
        w.set_close_to_tray(self.settings.close_to_tray);
        w.set_lib_full_view(self.settings.library_full_view);
        w.global::<crate::Vw>()
            .set_tile(self.settings.tile_size.clamp(90, 300) as f32);
        {
            let p = &self.settings.panes;
            let g = w.global::<crate::Vw>();
            g.set_lib_right(p.lib_right.clamp(280, 620) as f32);
            g.set_lib_filter(p.lib_filter.clamp(150, 340) as f32);
            g.set_dc_left(p.dc_left.clamp(140, 360) as f32);
            g.set_dc_right(p.dc_right.clamp(240, 560) as f32);
            g.set_right_collapsed(p.right_collapsed);
        }
        w.global::<crate::Dc>()
            .set_full_view(self.settings.discover_full_view);
        self.discover_restore_filters(&w);
        wire(&w);
        crate::editor::wire(&w);
        crate::converter::wire(&w);
        wire_multi(&w);
        help::wire(&w);
        color::wire(&w);
        discover::wire(&w);
        share::wire(&w);
        prefs::wire(&w);
        sensors::wire(&w);
        update::wire(&w);
        lists::wire(&w);
        stats::wire(&w);
        hover::wire(&w);
        routines::wire(&w);
        self.editor.push_all(&w);
        self.converter.push(&w);
        self.editor.start_timer();
        self.window = Some(w);
        self.push_export();
        self.push_prefs();
        self.update_check();
        if self.thumbs.is_empty() {
            self.request_all_thumbs();
        }
        self.refresh_all();
        self.push_playlists();
        self.push_virtual();
        self.refresh_autostart();
        self.push_help();
        self.push_assist();
        self.maybe_start_tour();
        if let Some(w) = &self.window {
            let _ = w.show();
            round_corners(w);
        }
    }

    /// Fenster schließen. Mit Tray: Fenster wird freigegeben, Programm läuft weiter.
    pub fn close_window(&mut self) -> slint::CloseRequestResponse {
        // Ungespeicherte Änderungen im Editor: erst fragen (Speichern, Nicht speichern,
        // Abbrechen), auch wenn das Fenster nur in den Infobereich geht. Rückfrage ohne
        // gehaltenen Zustand (der Dialog hat eine eigene Schleife).
        if self.editor.dirty() {
            Timer::single_shot(Duration::from_millis(10), || {
                crate::editor::confirm_discard(|| {
                    let r = with_app(|a| a.close_window());
                    if matches!(r, Some(slint::CloseRequestResponse::HideWindow))
                        && let Some(w) =
                            with_app(|a| a.window.as_ref().map(|w| w.clone_strong())).flatten()
                    {
                        let _ = w.hide();
                    }
                });
            });
            return slint::CloseRequestResponse::KeepWindowShown;
        }
        if !self.settings.close_to_tray {
            let _ = slint::quit_event_loop();
            return slint::CloseRequestResponse::HideWindow;
        }
        // Erst nach dem Rückruf freigeben. Bilder für Kacheln und Vorschau gleich mit,
        // sie werden beim nächsten Öffnen neu berechnet.
        self.editor.stop_timer();
        self.editor.suspend();
        self.converter.suspend();
        Timer::single_shot(Duration::from_millis(50), || {
            with_app(|a| {
                let _ = a.engine.send(Cmd::Watch(false));
                a.window = None;
                a.preview = None;
                a.thumbs.clear();
                a.tiles.set_vec(Vec::new());
            });
        });
        slint::CloseRequestResponse::HideWindow
    }

    fn refresh_all(&mut self) {
        self.rebuild_displays();
        self.rebuild_tiles();
        self.rebuild_device_cards();
        self.push_display_settings();
        self.push_selection();
        self.push_notice();
        self.push_footer();
        self.request_preview(None);
    }

    // ------------------------------------------------------------------ Displays

    fn current_key(&self) -> Option<String> {
        let w = self.window.as_ref();
        let idx = w.map(|w| w.get_display_index()).unwrap_or(0).max(0) as usize;
        self.display_keys
            .get(idx)
            .cloned()
            .or_else(|| self.settings.selected_display.clone())
    }

    fn device(&self, key: &str) -> Option<&DeviceState> {
        self.devices.iter().find(|d| d.info.key == key)
    }

    fn current_model(&self) -> Option<Model> {
        let key = self.current_key()?;
        self.device(&key).and_then(|d| d.info.model.clone())
    }

    fn entry_for(&self, d: &DeviceState) -> DisplayEntry {
        let label = info_label(&d.info)
            .or_else(|| d.info.product.clone())
            .unwrap_or_else(|| t("display.unknown"));
        let vendor_busy = !d.info.is_virtual && !d.connected && !self.vendor_apps.is_empty();
        let state = if d.info.is_virtual {
            1
        } else if vendor_busy {
            2
        } else if d.info.model.is_none() {
            3
        } else if d
            .info
            .model
            .as_ref()
            .is_some_and(|m| m.status == Status::Ungeprueft)
            && !d.has_consent
        {
            2
        } else {
            0
        };
        let sub = if d.info.is_virtual {
            t("display.virtual_sub")
        } else if d.connected {
            t("display.connected")
        } else if vendor_busy {
            t("display.vendor_busy")
        } else {
            match state {
                2 => t("display.needs_consent"),
                3 => t("display.unsupported"),
                _ => t("display.ready"),
            }
        };
        DisplayEntry {
            key: d.info.key.clone().into(),
            label: if d.info.is_virtual {
                format!("{} ({})", label, t("display.virtual"))
            } else {
                label
            }
            .into(),
            sub: sub.into(),
            state,
        }
    }

    fn rebuild_displays(&mut self) {
        let mut list: Vec<&DeviceState> = self.devices.iter().collect();
        list.sort_by_key(|d| (d.info.is_virtual, d.info.key.clone()));
        let entries: Vec<DisplayEntry> = list.iter().map(|d| self.entry_for(d)).collect();
        let keys: Vec<String> = list.iter().map(|d| d.info.key.clone()).collect();

        // Auswahl: gemerkte, sonst erstes echtes Display, sonst virtuell.
        let wanted = self
            .settings
            .selected_display
            .clone()
            .filter(|k| keys.contains(k));
        let first_real = list
            .iter()
            .find(|d| !d.info.is_virtual)
            .map(|d| d.info.key.clone());
        let pick = match (wanted, first_real) {
            (Some(w), Some(r)) if !self.user_picked_display && w.starts_with("virtual:") => r,
            (Some(w), _) => w,
            (None, Some(r)) => r,
            (None, None) => keys.first().cloned().unwrap_or_default(),
        };
        let idx = keys.iter().position(|k| *k == pick).unwrap_or(0) as i32;
        self.display_keys = keys;
        self.displays.set_vec(entries);
        if let Some(w) = &self.window {
            w.set_display_index(idx);
            let real = self
                .devices
                .iter()
                .any(|d| !d.info.is_virtual && d.info.model.is_some());
            w.set_no_real_display(!real);
            w.set_vendor_app(self.vendor_apps.join(", ").into());
            w.set_tile_aspect(self.design_aspect());
        }
        if !pick.is_empty() {
            self.settings.selected_display = Some(pick);
        }
    }

    fn design_aspect(&self) -> f32 {
        let Some(m) = self.current_model() else {
            return 4.0;
        };
        let rot = self.current_rotation();
        let vis = visible_in_design(m.visible, m.framebuffer, rot);
        vis.width as f32 / vis.height.max(1) as f32
    }

    /// Sichtbarer Bereich des gewählten Displays in Design-Ausrichtung (Breite, Höhe).
    /// Ganzer Bildspeicher in der gewählten Ausrichtung (inklusive verdecktem Rand).
    fn full_size(&self) -> Option<(u32, u32)> {
        let m = self.current_model()?;
        let d = de_render::design_size(m.framebuffer, self.current_rotation());
        Some((d.width, d.height))
    }

    /// Für welches Display ein Theme gemacht ist (`meta.display`), zwischengespeichert.
    fn theme_display(&self, id: u64) -> String {
        self.theme_info(id).0
    }

    /// `meta.display` und ob das Theme aus einer TURZX-Datei umgewandelt wurde (Tag `turzx`).
    fn theme_info(&self, id: u64) -> (String, bool) {
        if let Some(d) = self.theme_meta.borrow().get(&id) {
            return d.clone();
        }
        let d = self
            .library
            .get(id)
            .filter(|i| i.kind == Kind::Theme)
            .and_then(|i| de_theme::Package::load_theme_only(&i.path).ok())
            .map(|t| (t.meta.display, t.meta.tags.iter().any(|g| g == "turzx")))
            .unwrap_or_default();
        self.theme_meta.borrow_mut().insert(id, d.clone());
        d
    }

    fn target_size(&self) -> Option<(u32, u32)> {
        let m = self.current_model()?;
        let vis = visible_in_design(m.visible, m.framebuffer, self.current_rotation());
        Some((vis.width, vis.height))
    }

    /// Passt der Eintrag aufs gewählte Display? 0 genau, 1 skaliert, 2 passt nicht, -1 unbekannt.
    /// Dazu die Quellgröße, soweit bekannt.
    fn item_fit(&self, id: u64) -> (i32, Option<(u32, u32)>) {
        let Some(target) = self.target_size() else {
            return (-1, None);
        };
        let Some(item) = self.library.get(id) else {
            return (-1, None);
        };
        // Webseiten werden in der Größe des Displays gezeichnet.
        if item.kind == Kind::Web || item.is_docked() {
            return (0, Some(target));
        }
        // Themes, die ausdrücklich für dieses Display gemacht sind, passen.
        if item.kind == Kind::Theme
            && let Some(m) = self.current_model()
        {
            let d = self.theme_display(id);
            if !d.is_empty() && d == m.id {
                return (0, self.thumbs.get(&id).map(|t| t.dims));
            }
        }
        let Some(dims) = self.thumbs.get(&id).map(|t| t.dims) else {
            return (-1, None);
        };
        // Für den ganzen Bildspeicher gemacht (mit verdecktem Rand): wird 1:1 gezeigt.
        if let Some(m) = self.current_model() {
            let full = de_render::design_size(
                m.framebuffer,
                de_render::rotation_for(m.framebuffer, Some(dims)),
            );
            if dims == (full.width, full.height) {
                return (0, Some(dims));
            }
        }
        let target = self.target_for(dims).unwrap_or(target);
        let st = match de_render::fit_state(dims, target) {
            de_render::FitState::Exact => 0,
            de_render::FitState::Scaled => 1,
            de_render::FitState::Mismatch => 2,
        };
        (st, Some(dims))
    }

    /// Ausrichtung des gewählten Displays für Inhalte ohne eigene Größe (quer). Was ein Eintrag
    /// tatsächlich bekommt, bestimmt seine Größe (siehe [`de_render::rotation_for`]).
    fn current_rotation(&self) -> Rotation {
        match self.current_model() {
            Some(m) => de_render::rotation_for(m.framebuffer, None),
            None => Rotation::R0,
        }
    }

    /// Wie [`Self::current_rotation`], für ein bestimmtes Display.
    pub(super) fn display_rotation(&self, key: &str) -> Rotation {
        match self.device(key).and_then(|d| d.info.model.clone()) {
            Some(m) => de_render::rotation_for(m.framebuffer, None),
            None => Rotation::R0,
        }
    }

    /// Sichtbare Größe auf dem gewählten Display für Inhalt der Größe `dims`.
    fn target_for(&self, dims: (u32, u32)) -> Option<(u32, u32)> {
        let m = self.current_model()?;
        let rot = de_render::rotation_for(m.framebuffer, Some(dims));
        let vis = visible_in_design(m.visible, m.framebuffer, rot);
        Some((vis.width, vis.height))
    }

    pub fn select_display(&mut self, idx: i32) {
        if let Some(k) = self.display_keys.get(idx.max(0) as usize) {
            self.settings.selected_display = Some(k.clone());
            self.user_picked_display = true;
            self.schedule_save();
        }
        if let Some(w) = &self.window {
            w.set_tile_aspect(self.design_aspect());
        }
        self.rebuild_tiles();
        // Kacheln zeigen, was das jetzt gewählte Display zeigen würde.
        self.request_all_thumbs();
        // „Entdecken“: passend-Markierung und „Dein Display“ folgen der Auswahl.
        self.push_discover();
        self.push_selection();
        self.push_display_settings();
        self.push_footer();
        self.push_now_playing();
        self.request_preview(None);
    }

    fn push_display_settings(&mut self) {
        let key = self.current_key().unwrap_or_default();
        let ds = self.settings.display(&key);
        if let Some(w) = &self.window {
            w.set_brightness(ds.brightness as f32);
            w.set_preview_aspect(self.design_aspect());
        }
        self.push_color();
    }

    pub fn brightness_changed(&mut self, v: f32) {
        let Some(key) = self.current_key() else {
            return;
        };
        let b = v.round().clamp(0.0, 100.0) as u8;
        if self.settings.display(&key).brightness == b {
            return;
        }
        self.settings.display_mut(&key).brightness = b;
        self.schedule_save();
        let _ = self.engine.send(Cmd::Brightness {
            key: key.clone(),
            percent: b,
        });
        if let Some(tr) = &self.tray {
            tr.set_brightness_checked(b);
        }
        self.request_preview(None);
    }

    pub fn set_brightness_from_tray(&mut self, b: u8) {
        if let Some(w) = &self.window {
            w.set_brightness(b as f32);
        }
        self.brightness_changed(b as f32);
    }

    // ------------------------------------------------------------------ Bibliothek

    fn fits_filter(&self, id: u64, title: &str) -> bool {
        if self.fav_only && !self.library.get(id).is_some_and(|i| i.favorite) {
            return false;
        }
        let animated = self.library.get(id).is_some_and(|i| i.kind.is_animated());
        if (self.kind_filter == 1 && animated) || (self.kind_filter == 2 && !animated) {
            return false;
        }
        if !self.cat_filter.is_empty()
            && !self
                .discover_entry_of(id)
                .is_some_and(|e| e.in_category(&self.cat_filter))
        {
            return false;
        }
        if !self.search.is_empty() && !self.matches_search(id, title) {
            return false;
        }
        match (self.orient, self.thumbs.get(&id)) {
            (1, Some(t)) => t.dims.0 >= t.dims.1,
            (2, Some(t)) => t.dims.0 < t.dims.1,
            _ => true,
        }
    }

    /// Suche der Bibliothek: Name, bei Themes aus „Entdecken“ auch Autor, Stichwörter und
    /// Kategorien.
    fn matches_search(&self, id: u64, title: &str) -> bool {
        let mut hay = title.to_lowercase();
        if let Some(e) = self.discover_entry_of(id) {
            let tags = e
                .tags
                .iter()
                .flat_map(|x| [x.clone(), de_ui::terms::label(x)]);
            let cats = e.categories.iter().map(|c| t(&format!("dc.cat.{c}")));
            for part in tags.chain(cats).chain([e.author.clone()]) {
                hay.push('\n');
                hay.push_str(&part.to_lowercase());
            }
        }
        hay.contains(&self.search.to_lowercase())
    }

    /// Kategorien, die es unter den Themes der Bibliothek gibt, mit Anzahl.
    fn push_library_categories(&self) {
        let Some(w) = &self.window else { return };
        let entries: Vec<_> = self
            .library
            .items
            .iter()
            .filter_map(|i| self.discover_entry_of(i.id))
            .collect();
        let mut cats = vec![crate::DcCat {
            key: "".into(),
            label: t("dc.cat.all").into(),
            count: self.library.items.len() as i32,
            ..Default::default()
        }];
        for (k, _) in de_ui::store::CATEGORIES {
            let n = entries.iter().filter(|e| e.in_category(k)).count();
            if n > 0 || self.cat_filter == *k {
                cats.push(crate::DcCat {
                    key: (*k).into(),
                    label: t(&format!("dc.cat.{k}")).into(),
                    count: n as i32,
                    ..Default::default()
                });
            }
        }
        w.set_lib_cats(ModelRc::new(VecModel::from(cats)));
    }

    /// Enthält die Bibliothek mehr als eine Art (z. B. Themes und Videos)?
    fn library_mixed(&self) -> bool {
        let mut kinds = self.library.items.iter().map(|i| kind_index(i.kind));
        kinds.next().is_some_and(|k| kinds.any(|x| x != k))
    }

    fn tile_for(&self, id: u64) -> Option<TileData> {
        let item = self.library.get(id)?;
        let title = self.shown_title(item);
        let thumb = self.thumbs.get(&id);
        let key = self.current_key().unwrap_or_default();
        // Art nur zeigen, wenn die Bibliothek verschiedene Arten enthält.
        let kind = if self.library_mixed() {
            kind_badge(item.kind)
        } else {
            String::new()
        };
        let size = self
            .item_fit(id)
            .1
            .map(|(w, h)| format!("{w} × {h}"))
            .unwrap_or_default();
        // Aus „Entdecken“: der Autor steht wie dort unter dem Namen.
        let by = self.discover_author(id);
        let sub = [by.as_str(), kind.as_str(), size.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        Some(TileData {
            id: id as i32,
            title: title.into(),
            thumb: thumb.map(|t| t.image.clone()).unwrap_or_default(),
            has_thumb: thumb.is_some(),
            missing: self.missing.get(&id).copied().unwrap_or(false),
            on_display: self.on_display.get(&key) == Some(&id),
            kind: kind.into(),
            sub: sub.into(),
            checked: self.checked.contains(&id),
            fit: self.item_fit(id).0,
            fav: item.favorite,
            aspect: thumb.map_or(4.0, |t| {
                let s = t.image.size();
                s.width as f32 / s.height.max(1) as f32
            }),
        })
    }

    fn rebuild_tiles(&mut self) {
        self.theme_meta.borrow_mut().clear();
        self.push_library_categories();
        let mut items: Vec<(String, u64)> = self
            .library
            .items
            .iter()
            .map(|i| (self.shown_title(i), i.id))
            .filter(|(t, id)| self.fits_filter(*id, t))
            .collect();
        // Bibliotheksreihenfolge ist die Reihenfolge des Hinzufügens.
        if self.sort == 0 {
            items.sort_by_cached_key(|(t, _)| t.to_lowercase());
        }
        if self.sort_desc {
            items.reverse();
        }
        let tiles: Vec<TileData> = items
            .iter()
            .filter_map(|(_, id)| self.tile_for(*id))
            .collect();
        // Gleiche Kacheln in gleicher Reihenfolge (z. B. nach „Anzeigen“): nur geänderte Zeilen
        // ersetzen. Ein neues Modell würde die Liste nach oben springen lassen.
        let same = tiles.len() == self.tiles.row_count()
            && tiles
                .iter()
                .enumerate()
                .all(|(i, t)| self.tiles.row_data(i).is_some_and(|o| o.id == t.id));
        if same {
            for (i, t) in tiles.into_iter().enumerate() {
                if self.tiles.row_data(i).as_ref() != Some(&t) {
                    self.tiles.set_row_data(i, t);
                }
            }
        } else {
            self.tiles.set_vec(tiles);
        }
        if let Some(w) = &self.window {
            w.set_library_count(self.library.items.len() as i32);
        }
        self.push_checked();
    }

    // ------------------------------------------------------------------ Mehrfachauswahl

    fn push_checked(&mut self) {
        let lib = &self.library;
        self.checked.retain(|id| lib.get(*id).is_some());
        if let Some(w) = &self.window {
            w.set_checked_count(self.checked.len() as i32);
        }
    }

    pub fn toggle_check(&mut self, id: i32) {
        let Ok(id) = u64::try_from(id) else { return };
        if !self.checked.remove(&id) {
            self.checked.insert(id);
        }
        self.update_tile(id);
        self.push_checked();
    }

    /// Alle gerade sichtbaren Kacheln (nach Suche und Filter) abhaken.
    pub fn check_all(&mut self) {
        let ids: Vec<u64> = self.tiles.iter().map(|t| t.id as u64).collect();
        self.checked.extend(ids.iter().copied());
        for id in ids {
            self.update_tile(id);
        }
        self.push_checked();
    }

    pub fn clear_checks(&mut self) {
        let ids: Vec<u64> = std::mem::take(&mut self.checked).into_iter().collect();
        for id in ids {
            self.update_tile(id);
        }
        self.push_checked();
    }

    /// Der ausgewählte Eintrag (Menü der rechten Spalte).
    pub fn delete_targets(&self) -> Vec<u64> {
        self.selected.into_iter().collect()
    }

    /// Titel eines Eintrags (für die Rückfrage).
    pub fn item_title(&self, id: u64) -> String {
        self.library
            .get(id)
            .map(|i| self.shown_title(i))
            .unwrap_or_default()
    }

    /// Dateien, die mit diesen Einträgen gelöscht werden: Bilder, GIFs, Videos und Themes,
    /// nicht Diashow-Ordner (könnten ganze Bilderordner sein), Webseiten und Fenster. Dateien,
    /// die ein anderer Eintrag noch benutzt, bleiben.
    fn files_of(&self, ids: &[u64]) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for item in self.library.items.iter().filter(|i| ids.contains(&i.id)) {
            if !matches!(
                item.kind,
                Kind::Image | Kind::Gif | Kind::Video | Kind::Theme
            ) {
                continue;
            }
            let shared = self
                .library
                .items
                .iter()
                .any(|o| !ids.contains(&o.id) && o.path == item.path);
            if !shared && item.path.is_file() && !out.contains(&item.path) {
                out.push(item.path.clone());
            }
        }
        out
    }

    /// Einträge löschen: aus der Bibliothek nehmen und ihre Dateien in den Papierkorb legen.
    pub fn delete_items(&mut self, ids: Vec<u64>) {
        if ids.is_empty() {
            return;
        }
        let files = self.files_of(&ids);
        for &id in &ids {
            self.library.remove(id);
            self.share_forget(id);
            self.forget_item_in_playlists(id);
            self.thumbs.remove(&id);
            self.checked.remove(&id);
            if self.selected == Some(id) {
                self.selected = None;
                self.preview = None;
            }
        }
        self.discover.in_library.retain(|_, lib| !ids.contains(lib));
        self.save_now();
        self.rebuild_tiles();
        self.push_selection();
        self.push_discover();
        let failed = files.iter().filter(|p| !trash::to_recycle_bin(p)).count();
        self.show_toast(if failed > 0 {
            tf("lib.del.failed", &[("0", &failed.to_string())])
        } else {
            tf("lib.del.done", &[("0", &ids.len().to_string())])
        });
    }

    fn update_tile(&mut self, id: u64) {
        let Some(tile) = self.tile_for(id) else {
            return;
        };
        for i in 0..self.tiles.row_count() {
            if self.tiles.row_data(i).is_some_and(|t| t.id == id as i32) {
                self.tiles.set_row_data(i, tile);
                return;
            }
        }
        // Noch nicht sichtbar (z. B. Ausrichtung war unbekannt): Filter neu anwenden.
        self.rebuild_tiles();
    }

    /// Favorit an/aus (privat). Bei Themes aus „Entdecken“ zählt der Server das anonym mit.
    pub fn toggle_fav(&mut self, id: i32) {
        let Ok(id) = u64::try_from(id) else { return };
        let Some(item) = self.library.items.iter_mut().find(|i| i.id == id) else {
            return;
        };
        item.favorite = !item.favorite;
        let (on, path) = (item.favorite, item.path.clone());
        self.schedule_save();
        if self.fav_only {
            self.rebuild_tiles();
        } else {
            self.update_tile(id);
        }
        self.show_toast(t(if on {
            "lib.fav_added"
        } else {
            "lib.fav_removed"
        }));
        self.stats_fav(&path, on);
    }

    pub fn filter_changed(&mut self) {
        if let Some(w) = &self.window {
            self.search = w.get_search().to_string();
            self.orient = w.get_orient_filter();
            self.kind_filter = w.get_kind_filter();
            self.fav_only = w.get_fav_only();
            self.sort = w.get_sort();
            self.sort_desc = w.get_sort_desc();
            self.cat_filter = w.get_cat_filter().to_string();
        }
        self.rebuild_tiles();
    }

    pub fn reset_filter(&mut self) {
        self.search.clear();
        self.orient = 0;
        self.kind_filter = 0;
        self.fav_only = false;
        self.cat_filter.clear();
        if let Some(w) = &self.window {
            w.set_cat_filter("".into());
            w.set_search("".into());
            w.set_orient_filter(0);
            w.set_kind_filter(0);
            w.set_fav_only(false);
        }
        self.rebuild_tiles();
    }

    pub fn add_paths(&mut self, files: Vec<PathBuf>, folder: Option<PathBuf>) {
        let mut added = Vec::new();
        for f in files {
            if let Some(id) = self.library.add(&f) {
                added.push(id);
            }
        }
        if let Some(dir) = folder {
            match self.library.add_folder(&dir) {
                Ok(ids) => {
                    if ids.is_empty() {
                        self.set_notice(Notice {
                            kind: 0,
                            title: "notice.folder_empty_title".into(),
                            title_args: vec![],
                            text: "notice.folder_empty_text".into(),
                            text_args: vec![],
                            detail: dir.display().to_string(),
                            action_key: String::new(),
                            action: NoticeAction::None,
                        });
                    }
                    added.extend(ids);
                }
                Err(e) => self.set_notice(Notice {
                    kind: 2,
                    title: "notice.folder_error_title".into(),
                    title_args: vec![],
                    text: "notice.folder_error_text".into(),
                    text_args: vec![],
                    detail: format!("{}: {e}", dir.display()),
                    action_key: String::new(),
                    action: NoticeAction::None,
                }),
            }
        }
        for id in &added {
            if let Some(i) = self.library.get(*id) {
                let _ = self.thumbs_tx.send(self.thumb_job(i));
            }
        }
        self.save_now();
        self.rebuild_tiles();
        if let Some(&first) = added.first()
            && self.selected.is_none()
        {
            self.select_tile(first);
        }
    }

    pub fn add_slideshow(&mut self, dir: PathBuf) {
        let Some(id) = self.library.add_slideshow(&dir) else {
            return;
        };
        if let Some(i) = self.library.get(id) {
            let _ = self.thumbs_tx.send(self.thumb_job(i));
        }
        self.save_now();
        self.rebuild_tiles();
        self.select_tile(id);
    }

    /// Webseite oder HTML-Datei hinzufügen (Eingabe aus dem Dialog).
    pub fn add_web(&mut self, input: &str) {
        let url = de_media::web::normalize_url(input);
        let Some(id) = self.library.add_web(&url) else {
            return;
        };
        self.added(id);
    }

    /// Fensterliste für den Auswahldialog.
    pub fn refresh_windows(&mut self) {
        self.windows = de_media::window::list_windows();
        if let Some(w) = &self.window {
            let rows: Vec<WindowEntry> = self
                .windows
                .iter()
                .map(|x| WindowEntry {
                    title: x.title.clone().into(),
                    exe: x.exe.clone().into(),
                })
                .collect();
            w.set_window_list(ModelRc::new(VecModel::from(rows)));
        }
    }

    pub fn add_window(&mut self, idx: i32) {
        let Some(info) = self.windows.get(idx as usize) else {
            return;
        };
        let spec = de_media::window::WindowMatch {
            exe: info.exe.clone(),
            title: info.title.clone(),
        }
        .to_spec();
        if let Some(id) = self.library.add_window(&spec) {
            self.added(id);
        }
    }

    fn added(&mut self, id: u64) {
        if let Some(i) = self.library.get(id) {
            let _ = self.thumbs_tx.send(self.thumb_job(i));
        }
        self.save_now();
        self.rebuild_tiles();
        self.select_tile(id);
    }

    pub fn rate_changed(&mut self) {
        let (Some(id), Some(w)) = (self.selected, &self.window) else {
            return;
        };
        let v = (w.get_rate().round() as u32).clamp(1, 30);
        if let Some(item) = self.library.get_mut(id) {
            item.rate = v;
        }
        self.schedule_save();
    }

    /// Festes Programmfenster: Schalter oder Kante für die Maus geändert.
    pub fn pin_changed(&mut self) {
        let (Some(id), Some(w)) = (self.selected, &self.window) else {
            return;
        };
        use de_core::library::CursorEdge as E;
        let pinned = w.get_pinned();
        let edge = [E::Bottom, E::Top, E::Left, E::Right, E::Off]
            [w.get_cursor_edge().clamp(0, 4) as usize];
        let Some(item) = self.library.get_mut(id) else {
            return;
        };
        if pinned && !item.pinned {
            // Merken, womit sich das Programm später von selbst starten lässt.
            let list = de_media::window::list_windows();
            let m = de_media::window::WindowMatch::parse(item.address.as_deref().unwrap_or(""));
            if let Some(cmd) = m
                .find(&list)
                .filter(|x| x.exe.eq_ignore_ascii_case(&m.exe))
                .and_then(|x| de_media::dock::launch_target(x.handle))
            {
                item.launch = Some(cmd);
            }
            // Flüssig genug zum Bedienen.
            item.rate = item.rate.max(15);
        }
        item.pinned = pinned;
        item.edge = edge;
        self.schedule_save();
        self.push_selection();
        self.request_preview(None);
        // Läuft es gerade, gleich neu anzeigen.
        let keys: Vec<String> = self
            .on_display
            .iter()
            .filter(|(_, i)| **i == id)
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys {
            self.render_to(&k, id);
        }
    }

    pub fn set_foreground(&mut self, path: Option<PathBuf>) {
        let Some(item) = self.selected.and_then(|id| self.library.get_mut(id)) else {
            return;
        };
        item.foreground = path;
        self.push_selection();
        self.schedule_save();
        self.request_preview(None);
    }

    pub fn interval_changed(&mut self) {
        let (Some(id), Some(w)) = (self.selected, &self.window) else {
            return;
        };
        let v = (w.get_interval().round() as u32).clamp(1, 3600);
        if let Some(item) = self.library.get_mut(id) {
            item.interval = v;
        }
        self.schedule_save();
    }

    /// Eintrag aus der Bibliothek nehmen (Datei bleibt liegen).
    pub(crate) fn remove_item(&mut self, id: u64) {
        self.library.remove(id);
        self.share_forget(id);
        self.forget_item_in_playlists(id);
        self.thumbs.remove(&id);
        if self.selected == Some(id) {
            self.selected = None;
            self.preview = None;
        }
        self.save_now();
        self.rebuild_tiles();
        self.push_selection();
    }

    pub fn thumb_done(&mut self, d: ThumbDone) {
        match d.result {
            Ok((buf, dims)) => {
                self.thumbs.insert(
                    d.item,
                    Thumb {
                        image: Image::from_rgba8(buf),
                        dims,
                    },
                );
                self.missing.remove(&d.item);
            }
            Err(LoadError::Missing) => {
                self.missing.insert(d.item, true);
            }
            Err(LoadError::Unreadable(_)) => {
                self.missing.insert(d.item, true);
            }
        }
        self.update_tile(d.item);
        if self.selected == Some(d.item) {
            self.push_selection();
        }
        if self.pl_open.is_some() {
            self.push_now_playing();
        }
    }

    // ------------------------------------------------------------------ Auswahl & Vorschau

    pub fn select_tile(&mut self, id: u64) {
        self.selected = Some(id);
        self.push_selection();
        self.push_export();
        self.request_preview(None);
    }

    fn push_selection(&mut self) {
        let Some(w) = &self.window else { return };
        match self.selected.and_then(|id| self.library.get(id)) {
            Some(item) => {
                w.set_selected_id(item.id as i32);
                w.set_selected_title(self.shown_title(item).into());
                w.set_fit(match item.fit {
                    LibFit::Fill => 0,
                    LibFit::Contain => 1,
                    LibFit::Stretch => 2,
                });
                w.set_zoom(item.zoom as f32);
                w.set_offset_x(item.offset.0);
                w.set_offset_y(item.offset.1);
                w.set_selected_kind(kind_index(item.kind));
                let (fit, dims) = self.item_fit(item.id);
                w.set_selected_fit(fit);
                w.set_fit_detail(
                    match (dims, dims.and_then(|d| self.target_for(d))) {
                        (Some(d), Some(t)) => format!("{} × {}  →  {} × {}", d.0, d.1, t.0, t.1),
                        _ => String::new(),
                    }
                    .into(),
                );
                w.set_interval(item.interval as f32);
                w.set_rate(item.rate as f32);
                w.set_pinned(item.pinned);
                w.set_cursor_edge(item.edge as i32);
                w.set_mirror_h(item.mirror_h);
                w.set_mirror_v(item.mirror_v);
                w.set_filter_index(item.filter as i32);
                w.set_speed(item.speed as f32);
                let rows: Vec<ThemePropRow> = if item.kind == Kind::Theme {
                    theme_props(&item.path)
                        .iter()
                        .map(|p| theme_prop_row(p, item.props.get(&p.id)))
                        .collect()
                } else {
                    Vec::new()
                };
                w.set_theme_props(ModelRc::new(VecModel::from(rows)));
                w.set_fg_name(
                    item.foreground
                        .as_deref()
                        .map(file_name)
                        .unwrap_or_default()
                        .into(),
                );
            }
            None => {
                w.set_selected_id(-1);
                w.set_selected_title("".into());
                w.set_has_preview(false);
                w.set_theme_props(ModelRc::default());
            }
        }
        self.push_library_meta();
    }

    pub fn placement_changed(&mut self) {
        let (Some(id), Some(w)) = (self.selected, &self.window) else {
            return;
        };
        let (fit, zoom, ox, oy) = (
            w.get_fit(),
            w.get_zoom(),
            w.get_offset_x(),
            w.get_offset_y(),
        );
        if let Some(item) = self.library.get_mut(id) {
            let fit = match fit {
                1 => LibFit::Contain,
                2 => LibFit::Stretch,
                _ => LibFit::Fill,
            };
            if fit != item.fit {
                item.fit_chosen = true;
            }
            item.fit = fit;
            item.zoom = (zoom.round() as u32).clamp(10, 1000);
            item.offset = (ox, oy);
        }
        self.schedule_save();
        self.request_preview(None);
        self.refresh_thumb(id);
    }

    /// Spiegeln, Bildfilter oder Geschwindigkeit geändert.
    pub fn look_changed(&mut self) {
        let (Some(id), Some(w)) = (self.selected, &self.window) else {
            return;
        };
        use de_core::library::Filter as F;
        const FILTERS: [F; 8] = [
            F::None,
            F::Gray,
            F::Sepia,
            F::Invert,
            F::Warm,
            F::Cool,
            F::Vivid,
            F::Faded,
        ];
        let (mh, mv, fi, sp) = (
            w.get_mirror_h(),
            w.get_mirror_v(),
            w.get_filter_index(),
            w.get_speed(),
        );
        if let Some(item) = self.library.get_mut(id) {
            item.mirror_h = mh;
            item.mirror_v = mv;
            item.filter = FILTERS.get(fi.max(0) as usize).copied().unwrap_or(F::None);
            item.speed = (sp.round() as u32).clamp(25, 400);
        }
        self.schedule_save();
        self.request_preview(None);
        self.refresh_thumb(id);
    }

    /// Eigene Eigenschaft eines Themes in der Bibliothek geändert. Ungültige Werte (etwa eine
    /// halb getippte Farbe) werden nicht übernommen.
    pub fn theme_prop(&mut self, id: &str, value: &str) {
        let Some(sel) = self.selected else { return };
        let Some(item) = self.library.get_mut(sel) else {
            return;
        };
        let props = theme_props(&item.path);
        let Some(p) = props.iter().find(|p| p.id == id) else {
            return;
        };
        if !de_theme::edit::valid_prop_value(p, value.trim()) {
            return;
        }
        let value = value.trim().to_string();
        if value == p.default_text() {
            item.props.remove(id);
        } else {
            item.props.insert(id.to_string(), value);
        }
        // Farbfeld und Reglerwert aktualisieren, ohne das Textfeld neu aufzubauen.
        if let Some(w) = &self.window {
            let model = w.get_theme_props();
            for i in 0..model.row_count() {
                if let Some(mut r) = model.row_data(i)
                    && r.id == id
                {
                    let fresh = theme_prop_row(p, item.props.get(id));
                    r.swatch = fresh.swatch;
                    r.num = fresh.num;
                    if r.kind == 1 || r.kind == 2 {
                        r.value = fresh.value;
                    }
                    model.set_row_data(i, r);
                }
            }
        }
        self.schedule_save();
        self.request_preview(None);
    }

    pub fn theme_props_reset(&mut self) {
        if let Some(item) = self.selected.and_then(|id| self.library.get_mut(id)) {
            item.props.clear();
        }
        self.push_selection();
        self.schedule_save();
        self.request_preview(None);
    }

    pub fn reset_placement(&mut self) {
        if let Some(item) = self.selected.and_then(|id| self.library.get_mut(id)) {
            item.fit = if item.kind == Kind::Theme {
                LibFit::Contain
            } else {
                LibFit::Fill
            };
            item.fit_chosen = false;
            item.zoom = 100;
            item.offset = (0, 0);
        }
        self.push_selection();
        self.schedule_save();
        self.request_preview(None);
        if let Some(id) = self.selected {
            self.refresh_thumb(id);
        }
    }

    fn placement_for(&self, id: u64) -> Option<Placement> {
        let item = self.library.get(id)?;
        Some(Placement {
            fit: match item.fit {
                LibFit::Fill => Fit::Fill,
                LibFit::Contain => Fit::Contain,
                LibFit::Stretch => Fit::Stretch,
            },
            zoom: item.zoom as f32 / 100.0,
            offset: item.offset,
            rotation: self.current_rotation(),
            vendor_canvas: item.kind == Kind::Theme && self.theme_info(id).1,
        })
    }

    /// Berechnet die Vorschau neu; mit `send_to` geht das Ergebnis auch ans Display.
    fn request_preview(&mut self, send_to: Option<String>) {
        let (Some(id), Some(model)) = (self.selected, self.current_model()) else {
            if let Some(w) = &self.window {
                w.set_has_preview(false);
            }
            return;
        };
        self.request_render(id, model, send_to);
    }

    fn request_render(&mut self, id: u64, model: Model, send_to: Option<String>) {
        let Some(placement) = self.placement_for(id) else {
            return;
        };
        let Some(item) = self.library.get(id) else {
            return;
        };
        self.render_seq += 1;
        let key = send_to
            .clone()
            .or_else(|| self.current_key())
            .unwrap_or_default();
        let _ = self.render.send(RenderJob {
            seq: self.render_seq,
            entry: item.clone(),
            model,
            placement,
            brightness: self.settings.display(&key).brightness,
            color: (!key.is_empty()).then(|| self.fix_for(&key)),
            send_to,
        });
    }

    pub fn render_done(&mut self, d: RenderDone) {
        match d {
            RenderDone::Ok {
                seq,
                item,
                preview,
                frame,
                play,
                send_to,
            } => {
                if send_to.is_some() && send_to == self.editor_live {
                    self.editor_live_off();
                }
                if let Some(key) = send_to {
                    if let Some(frame) = frame {
                        self.pending_show.insert(key.clone(), item);
                        let _ = self.engine.send(Cmd::Show { key, frame });
                    } else if let Some(anim) = play {
                        self.pending_show.insert(key.clone(), item);
                        let _ = self.engine.send(Cmd::Play { key, anim });
                    }
                }
                if seq == self.render_seq && Some(item) == self.selected {
                    let img = Image::from_rgba8(preview);
                    self.preview = Some(img.clone());
                    if let Some(w) = &self.window {
                        w.set_preview(img);
                        w.set_has_preview(true);
                    }
                }
            }
            RenderDone::Failed {
                item,
                path,
                foreground,
                error,
            } => {
                let title = path.display().to_string();
                let (text, detail) = match error {
                    LoadError::Missing => ("notice.file_missing_text", title),
                    LoadError::Unreadable(e) => {
                        ("notice.file_unreadable_text", format!("{title}\n{e}"))
                    }
                };
                if !foreground {
                    self.missing.insert(item, true);
                    self.update_tile(item);
                }
                self.set_notice(Notice {
                    kind: 2,
                    title: if foreground {
                        "notice.fg_title".into()
                    } else {
                        "notice.file_title".into()
                    },
                    title_args: vec![],
                    text: text.into(),
                    text_args: vec![],
                    detail,
                    action_key: String::new(),
                    action: NoticeAction::None,
                });
                if let Some(w) = &self.window {
                    w.set_has_preview(false);
                }
            }
        }
    }

    // ------------------------------------------------------------------ Anzeigen

    pub fn show_now(&mut self) {
        let Some(id) = self.selected else { return };
        let Some(key) = self.current_key() else {
            return;
        };
        let Some(model) = self.current_model() else {
            self.fail(&key, FailKind::Unsupported, String::new());
            return;
        };
        self.last_attempt = Some((key.clone(), id));
        self.stop_playlist_for_single(&key);
        self.request_render(id, model, Some(key));
    }

    /// Testbild in Design-Koordinaten (so, wie man es auf dem Display sieht):
    /// `0` Lineal, `1` Farben, `10`–`13` Kalibrierung.
    pub(super) fn pattern_image(&self, key: &str, pattern: i32) -> Option<image::RgbaImage> {
        let model = self.device(key).and_then(|d| d.info.model.clone())?;
        let rot = self.display_rotation(key);
        let design = design_size(model.framebuffer, rot);
        let vis = visible_in_design(model.visible, model.framebuffer, rot);
        Some(match pattern {
            0 => patterns::ruler(design, vis),
            10..=14 => patterns::calibration(design, vis, (pattern - 10) as u32),
            _ => patterns::colors(design, vis),
        })
    }

    /// Zeigt ein Testbild auf dem Display und gibt es (in Design-Koordinaten) zurück.
    pub fn test_pattern(&mut self, key: &str, pattern: i32) -> Option<image::RgbaImage> {
        let img = self.pattern_image(key, pattern)?;
        let rot = self.display_rotation(key);
        if self.editor_live.as_deref() == Some(key) {
            self.editor_live_off();
        }
        self.stop_playlist_for_single(key);
        self.pending_show.remove(key);
        let _ = self.engine.send(Cmd::Show {
            key: key.to_string(),
            frame: design_to_framebuffer(&img, rot),
        });
        Some(img)
    }

    pub fn grant(&mut self, key: &str) {
        let _ = self.engine.send(Cmd::Grant {
            key: key.to_string(),
        });
        self.clear_notice();
    }

    pub fn rescan(&mut self) {
        let _ = self.engine.send(Cmd::Rescan);
    }

    // ------------------------------------------------------------------ Engine-Ereignisse

    pub fn on_engine(&mut self, ev: Event) {
        match ev {
            Event::Devices {
                devices,
                vendor_apps,
            } => {
                self.devices = devices;
                self.vendor_apps = vendor_apps;
                self.send_all_colors();
                self.rebuild_displays();
                self.rebuild_device_cards();
                self.push_display_settings();
                self.push_footer();
                self.rebuild_tiles();
                self.restore_last_images();
                if self.selected.is_none()
                    && let Some(id) = self
                        .current_key()
                        .and_then(|k| self.settings.display(&k).last_item)
                        .filter(|id| self.library.get(*id).is_some())
                {
                    self.selected = Some(id);
                    self.push_selection();
                }
                self.request_preview(None);
                if let Some(tr) = &self.tray {
                    tr.set_status(&self.tray_status());
                }
            }
            Event::Shown { key } | Event::Reconnected { key } => {
                if let Some(id) = self.pending_show.remove(&key) {
                    self.on_display.insert(key.clone(), id);
                    self.settings.display_mut(&key).last_item = Some(id);
                    self.schedule_save();
                } else {
                    // Testbild oder erneutes Senden: Bibliotheksmarke bleibt beim alten Eintrag.
                }
                if matches!(self.notice.as_ref().map(|n| n.kind), Some(1) | Some(2)) {
                    self.clear_notice();
                }
                let name = self
                    .device(&key)
                    .and_then(|d| info_label(&d.info))
                    .unwrap_or_default();
                if !self.is_playing(&key) {
                    self.show_toast(tf("toast.shown", &[("display", &name)]));
                }
                self.rebuild_tiles();
                self.push_footer();
                self.rebuild_device_cards();
                self.rebuild_displays();
            }
            Event::Failed { key, kind, detail } => {
                self.pending_show.remove(&key);
                self.fail(&key, kind, detail);
            }
        }
    }

    fn fail(&mut self, key: &str, kind: FailKind, detail: String) {
        let name = self
            .device(key)
            .and_then(|d| info_label(&d.info))
            .unwrap_or_else(|| key.to_string());
        let args = vec![("display".to_string(), name)];
        let n = match kind {
            FailKind::NeedsConsent => Notice {
                kind: 1,
                title: "fail.consent_title".into(),
                title_args: args.clone(),
                text: "fail.consent_text".into(),
                text_args: args,
                detail,
                action_key: "fail.consent_action".into(),
                action: NoticeAction::GoDevices,
            },
            FailKind::Unsupported => Notice {
                kind: 2,
                title: "fail.unsupported_title".into(),
                title_args: args.clone(),
                text: "fail.unsupported_text".into(),
                text_args: args,
                detail,
                action_key: String::new(),
                action: NoticeAction::None,
            },
            FailKind::Missing => Notice {
                kind: 2,
                title: "fail.missing_title".into(),
                title_args: args.clone(),
                text: "fail.missing_text".into(),
                text_args: args,
                detail,
                action_key: "nodev.rescan".into(),
                action: NoticeAction::Rescan,
            },
            FailKind::Busy => Notice {
                kind: 1,
                title: "fail.busy_title".into(),
                title_args: args.clone(),
                text: "fail.busy_text".into(),
                text_args: args,
                detail,
                action_key: "fail.retry".into(),
                action: NoticeAction::Retry,
            },
            FailKind::Send => Notice {
                kind: 2,
                title: "fail.send_title".into(),
                title_args: args.clone(),
                text: "fail.send_text".into(),
                text_args: args,
                detail,
                action_key: "fail.retry".into(),
                action: NoticeAction::Retry,
            },
            FailKind::Media => Notice {
                kind: 2,
                title: "fail.media_title".into(),
                title_args: args.clone(),
                text: "fail.media_text".into(),
                text_args: args,
                detail,
                action_key: String::new(),
                action: NoticeAction::None,
            },
        };
        self.set_notice(n);
        self.rebuild_displays();
        self.rebuild_device_cards();
    }

    /// Nach dem Start: das zuletzt gezeigte Bild wieder auf jedes Display bringen.
    fn restore_last_images(&mut self) {
        let lists: Vec<(String, u8)> = self
            .devices
            .iter()
            .filter(|d| !self.restored.contains(&d.info.key))
            .filter(|d| {
                d.info.model.as_ref().is_some_and(|m| {
                    m.status != Status::Ungeprueft || d.has_consent || d.info.is_virtual
                })
            })
            .filter(|d| self.settings.display(&d.info.key).playlist.is_some())
            .map(|d| {
                let b = self.settings.display(&d.info.key).brightness;
                (d.info.key.clone(), b)
            })
            .collect();
        for (key, b) in lists {
            let _ = self.engine.send(Cmd::Brightness {
                key: key.clone(),
                percent: b,
            });
            if self.restore_playlist(&key) {
                self.restored.insert(key);
            }
        }
        let candidates: Vec<(String, u64, Model)> = self
            .devices
            .iter()
            .filter(|d| !self.restored.contains(&d.info.key))
            .filter_map(|d| {
                let m = d.info.model.clone()?;
                if m.status == Status::Ungeprueft && !d.has_consent && !d.info.is_virtual {
                    return None;
                }
                let id = self.settings.display(&d.info.key).last_item?;
                self.library.get(id)?;
                Some((d.info.key.clone(), id, m))
            })
            .collect();
        for (key, id, model) in candidates {
            self.restored.insert(key.clone());
            let brightness = self.settings.display(&key).brightness;
            // Helligkeit zuerst vormerken; die Engine sendet sie zusammen mit dem Bild.
            let _ = self.engine.send(Cmd::Brightness {
                key: key.clone(),
                percent: brightness,
            });
            let Some(placement) = self.placement_for(id) else {
                continue;
            };
            let Some(item) = self.library.get(id) else {
                continue;
            };
            self.render_seq += 1;
            let _ = self.render.send(RenderJob {
                seq: self.render_seq,
                entry: item.clone(),
                model,
                placement,
                brightness,
                color: Some(self.fix_for(&key)),
                send_to: Some(key),
            });
        }
    }

    fn rebuild_device_cards(&mut self) {
        let mut list: Vec<&DeviceState> = self.devices.iter().collect();
        list.sort_by_key(|d| (d.info.is_virtual, d.info.key.clone()));
        let cards: Vec<DeviceCardData> = list
            .iter()
            .map(|d| DeviceCardData {
                key: d.info.key.clone().into(),
                name: info_label(&d.info)
                    .or_else(|| d.info.product.clone())
                    .unwrap_or_else(|| t("display.unknown"))
                    .into(),
                model_id: d
                    .info
                    .model
                    .as_ref()
                    .map(|m| m.id.clone())
                    .unwrap_or_default()
                    .into(),
                usb: d
                    .info
                    .usb_id
                    .map(|(v, p)| format!("USB {v:04x}:{p:04x}"))
                    .unwrap_or_default()
                    .into(),
                status: match d.info.model.as_ref().map(|m| m.status) {
                    Some(Status::Bestaetigt) => 0,
                    Some(Status::ExternBestaetigt) => 1,
                    Some(Status::Ungeprueft) => 2,
                    None => 3,
                },
                connected: d.connected,
                firmware: d.firmware.clone().unwrap_or_default().into(),
                is_virtual: d.info.is_virtual,
                has_consent: d.has_consent,
            })
            .collect();
        self.device_cards.set_vec(cards);
    }

    // ------------------------------------------------------------------ Hinweise

    fn set_notice(&mut self, n: Notice) {
        self.notice = Some(n);
        if let Some(w) = &self.window {
            w.set_notice_detail(false);
        }
        self.push_notice();
    }

    pub fn clear_notice(&mut self) {
        self.notice = None;
        self.push_notice();
    }

    fn push_notice(&mut self) {
        let Some(w) = &self.window else { return };
        let data = match &self.notice {
            None => NoticeData::default(),
            Some(n) => NoticeData {
                visible: true,
                kind: n.kind,
                title: tf(&n.title, &pairs(&n.title_args)).into(),
                text: tf(&n.text, &pairs(&n.text_args)).into(),
                detail: n.detail.clone().into(),
                action: if n.action_key.is_empty() {
                    SharedString::new()
                } else {
                    t(&n.action_key).into()
                },
            },
        };
        w.set_notice(data);
    }

    pub fn notice_action(&mut self) {
        let action = self.notice.as_ref().map(|n| n.action.clone());
        match action {
            Some(NoticeAction::Retry) => {
                self.clear_notice();
                if let Some((key, id)) = self.last_attempt.clone() {
                    let _ = self.engine.send(Cmd::Rescan);
                    if let Some(m) = self.device(&key).and_then(|d| d.info.model.clone()) {
                        self.request_render(id, m, Some(key));
                    }
                }
            }
            Some(NoticeAction::Rescan) => {
                self.clear_notice();
                self.rescan();
            }
            Some(NoticeAction::GoDevices) => {
                self.clear_notice();
                if let Some(w) = &self.window {
                    w.set_tab(3);
                }
            }
            _ => self.clear_notice(),
        }
    }

    // ------------------------------------------------------------------ Editor

    pub fn editor_tick(&mut self) {
        if let Some(w) = &self.window {
            self.editor.tick(w);
        }
        self.tour_check();
    }

    /// Größe für ein neues Theme: sichtbare Fläche des gewählten Displays in seiner Drehung.
    /// Größe neuer Themes: der ganze Bildspeicher des gewählten Displays in seiner
    /// Ausrichtung (so wie die Hersteller-App, inklusive verdecktem Rand).
    pub fn editor_canvas_size(&self) -> (u32, u32) {
        self.full_size().unwrap_or((1920, 480))
    }

    /// Katalog-Kennung des gewählten Displays (leer ohne Display).
    pub fn editor_display_id(&self) -> String {
        self.current_model()
            .map(|m| m.id.clone())
            .unwrap_or_default()
    }

    /// Theme aus der Bibliothek im Editor öffnen.
    pub fn edit_selected(&mut self) {
        let Some(item) = self.selected.and_then(|id| self.library.get(id)) else {
            return;
        };
        if item.kind != Kind::Theme {
            return;
        }
        let path = item.path.clone();
        let w = self.window.as_ref().map(|w| w.clone_strong());
        match self.editor.open(&path, w.as_ref()) {
            Ok(()) => {
                if let Some(w) = &w {
                    w.set_tab(4);
                }
            }
            Err(e) => self.show_toast(tf("ed.err.open", &[("err", &e)])),
        }
    }

    /// Nach dem Speichern: Kachel neu zeichnen und, falls das Theme gerade läuft, neu laden.
    pub fn editor_saved(&mut self, path: &std::path::Path) {
        let ids: Vec<u64> = self
            .library
            .items
            .iter()
            .filter(|i| i.kind == Kind::Theme && i.path == path)
            .map(|i| i.id)
            .collect();
        for id in &ids {
            if let Some(i) = self.library.get(*id) {
                let _ = self.thumbs_tx.send(self.thumb_job(i));
            }
        }
        let shown: Vec<(String, u64)> = self
            .on_display
            .iter()
            .filter(|(_, id)| ids.contains(id))
            .map(|(k, id)| (k.clone(), *id))
            .collect();
        for (key, id) in shown {
            if let Some(model) = self.device(&key).and_then(|d| d.info.model.clone()) {
                self.request_render(id, model, Some(key));
            }
        }
        self.show_toast(tf(
            "ed.saved",
            &[(
                "name",
                &path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
            )],
        ));
    }

    /// „Auf Display zeigen“ im Editor: an zeigt das Display den Editor live, jede Änderung
    /// sofort; aus kommt zurück, was vorher dort war.
    pub fn editor_show(&mut self) {
        let Some(key) = self.current_key() else {
            return;
        };
        if let Some(old) = self.editor_live.clone() {
            self.editor_live_off();
            // Das bisher live gezeigte Display bekommt seinen Inhalt zurück.
            if let (Some(id), Some(model)) = (
                self.on_display.get(&old).copied(),
                self.device(&old).and_then(|d| d.info.model.clone()),
            ) {
                self.request_render(id, model, Some(old.clone()));
            }
            if old == key {
                return;
            }
        }
        let Some(model) = self.current_model() else {
            self.fail(&key, FailKind::Unsupported, String::new());
            return;
        };
        let Some(feed) = self.editor.set_live(true) else {
            return;
        };
        self.stop_playlist_for_single(&key);
        self.pending_show.remove(&key);
        let placement = Placement {
            fit: Fit::Contain,
            zoom: 1.0,
            offset: (0, 0),
            rotation: self.current_rotation(),
            vendor_canvas: false,
        };
        let anim = MediaAnimation::new(Source::Editor(feed), Layers::new(model, placement, None));
        let _ = self.engine.send(Cmd::Play {
            key: key.clone(),
            anim: Box::new(anim),
        });
        self.editor_live = Some(key);
        if let Some(w) = &self.window {
            w.global::<crate::Ed>().set_live(true);
        }
    }

    /// Das Display folgt dem Editor nicht mehr (etwas anderes wird gezeigt).
    pub(super) fn editor_live_off(&mut self) {
        if self.editor_live.take().is_some() {
            self.editor.set_live(false);
            if let Some(w) = &self.window {
                w.global::<crate::Ed>().set_live(false);
            }
        }
    }

    // ------------------------------------------------------------------ Konverter

    pub fn converter_import(&mut self, p: &std::path::Path) {
        self.converter.import(p);
        if let Some(w) = &self.window {
            w.set_tab(2);
        }
        self.converter_push();
    }

    pub fn converter_push(&self) {
        if let Some(w) = &self.window {
            self.converter.push(w);
            self.push_export();
        }
    }

    /// Datei in die Bibliothek aufnehmen (oder vorhandenen Eintrag finden) und Kacheln auffrischen.
    pub fn add_to_library(&mut self, path: &std::path::Path) -> Option<u64> {
        let id = self.library.add(path)?;
        if let Some(i) = self.library.get(id) {
            let _ = self.thumbs_tx.send(self.thumb_job(i));
        }
        self.save_now();
        self.rebuild_tiles();
        Some(id)
    }

    /// Theme für den Export: das im Editor, sonst das in der Bibliothek ausgewählte.
    fn export_item(&self) -> Option<std::path::PathBuf> {
        let item = self.selected.and_then(|id| self.library.get(id))?;
        (item.kind == Kind::Theme).then(|| item.path.clone())
    }

    /// Themes, die man exportieren kann: (Schlüssel, Anzeige). Umgewandeltes, das im Editor,
    /// dann alle Themes der Bibliothek.
    pub fn export_choices(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        if let Some(p) = self.converter.converted() {
            v.push((
                "conv".to_string(),
                tf("cv.src_conv", &[("0", &p.theme.meta.name)]),
            ));
        }
        if self.editor.has_theme() {
            v.push((
                "editor".to_string(),
                tf("cv.src_editor", &[("0", &self.editor.name())]),
            ));
        }
        for it in self.library.items.iter().filter(|i| i.kind == Kind::Theme) {
            let name = it
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            v.push((format!("lib:{}", it.id), name));
        }
        v
    }

    /// Gewähltes Theme für den Export: das ausdrücklich gewählte, sonst das umgewandelte, das im
    /// Editor, das in der Bibliothek ausgewählte oder das erste.
    pub fn export_key(&self) -> Option<String> {
        let c = self.export_choices();
        let has = |k: &str| c.iter().any(|x| x.0 == k);
        let sel = self
            .export_item()
            .and(self.selected)
            .map(|id| format!("lib:{id}"));
        [
            Some(self.converter.export_pick.clone()),
            Some("conv".to_string()),
            Some("editor".to_string()),
            sel,
        ]
        .into_iter()
        .flatten()
        .find(|k| !k.is_empty() && has(k))
        .or_else(|| c.first().map(|x| x.0.clone()))
    }

    /// Theme-Auswahl der Export-Karte füllen.
    fn push_export(&self) {
        let Some(w) = &self.window else { return };
        let c = self.export_choices();
        let key = self.export_key();
        let g = w.global::<crate::Cv>();
        let i = c.iter().position(|x| Some(&x.0) == key.as_ref());
        g.set_export_choices(slint::ModelRc::new(slint::VecModel::from(
            c.iter()
                .map(|x| slint::SharedString::from(x.1.as_str()))
                .collect::<Vec<_>>(),
        )));
        g.set_export_choice(i.map_or(-1, |i| i as i32));
        g.set_export_source(i.map(|i| c[i].1.clone()).unwrap_or_default().into());
    }

    pub fn export_source(&mut self) -> Option<(de_theme::Package, String)> {
        let key = self.export_key()?;
        if key == "conv" {
            let p = self.converter.converted()?.clone();
            let name = p.theme.meta.name.clone();
            return Some((p, name));
        }
        if key == "editor"
            && let Some(p) = self.editor.package()
        {
            return Some((p.clone(), self.editor.name()));
        }
        let id: u64 = key.strip_prefix("lib:")?.parse().ok()?;
        let path = self.library.get(id)?.path.clone();
        match de_theme::Package::load(&path) {
            Ok(p) => {
                let name = p.theme.meta.name.clone();
                Some((p, name))
            }
            Err(e) => {
                self.show_toast(tf("ed.err.open", &[("err", &e.to_string())]));
                None
            }
        }
    }

    pub fn show_toast(&mut self, text: String) {
        self.toast = text;
        if let Some(w) = &self.window {
            w.set_toast(self.toast.clone().into());
        }
        self.toast_timer
            .start(slint::TimerMode::SingleShot, Duration::from_secs(4), || {
                with_app(|a| {
                    a.toast.clear();
                    if let Some(w) = &a.window {
                        w.set_toast("".into());
                    }
                });
            });
    }

    fn push_footer(&mut self) {
        let key = self.current_key().unwrap_or_default();
        let title = self
            .on_display
            .get(&key)
            .and_then(|id| self.library.get(*id))
            .map(|i| self.shown_title(i))
            .unwrap_or_default();
        if let Some(w) = &self.window {
            w.set_on_display_title(title.into());
            w.set_toast(self.toast.clone().into());
        }
    }

    pub fn tray_status(&self) -> String {
        let real: Vec<String> = self
            .devices
            .iter()
            .filter(|d| !d.info.is_virtual && d.info.model.is_some())
            .filter_map(|d| info_label(&d.info))
            .collect();
        if real.is_empty() {
            t("tray.no_display")
        } else {
            real.join(", ")
        }
    }

    // ------------------------------------------------------------------ Einstellungen

    pub fn language_changed(&mut self, idx: i32) {
        let lang = i18n::available()
            .get(idx.max(0) as usize)
            .copied()
            .unwrap_or_default();
        self.settings.language = lang;
        i18n::set(lang);
        self.schedule_save();
        if let Some(w) = &self.window {
            let g = w.global::<T>();
            g.set_rev(g.get_rev() + 1);
        }
        self.rebuild_displays();
        self.push_notice();
        self.converter_push();
        self.push_playlists();
        self.push_profiles();
        self.push_help();
        self.push_assist();
        self.push_discover();
        if let Some(tr) = &self.tray {
            tr.retranslate();
            tr.set_status(&self.tray_status());
        }
    }

    pub fn close_to_tray_changed(&mut self, v: bool) {
        self.settings.close_to_tray = v;
        self.schedule_save();
    }

    fn schedule_save(&mut self) {
        self.save_timer.start(
            slint::TimerMode::SingleShot,
            Duration::from_millis(800),
            || {
                with_app(|a| a.save_now());
            },
        );
    }

    pub fn save_now(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let r1 = self.settings.save(&dir);
        let r2 = self.library.save(&dir);
        if let Err(e) = r1.and(r2) {
            self.set_notice(Notice {
                kind: 2,
                title: "notice.save_title".into(),
                title_args: vec![],
                text: "notice.save_text".into(),
                text_args: vec![],
                detail: e.to_string(),
                action_key: String::new(),
                action: NoticeAction::None,
            });
        }
    }

    pub fn open_page(&mut self, page: &str) {
        let Some(w) = &self.window else { return };
        match page {
            "editor" => w.set_tab(4),
            "entdecken" | "discover" => w.set_tab(1),
            "konverter" | "converter" => w.set_tab(2),
            "geraete" | "devices" => w.set_tab(3),
            "einstellungen" | "settings" => w.set_settings_open(true),
            _ => w.set_tab(0),
        }
    }

    pub fn current_brightness(&self) -> u8 {
        let key = self.current_key().unwrap_or_default();
        self.settings.display(&key).brightness
    }
}

fn pairs(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

/// „Wirklich löschen?“ und danach löschen.
fn confirm_delete(ids: Vec<u64>) {
    let title = match ids.as_slice() {
        [] => return,
        [one] => {
            let name = with_app(|a| a.item_title(*one)).unwrap_or_default();
            tf("lib.del.one", &[("0", &name)])
        }
        _ => tf("lib.del.many", &[("0", &ids.len().to_string())]),
    };
    let Some(w) = with_app(|a| a.window.as_ref().map(|w| w.clone_strong())).flatten() else {
        return;
    };
    let buttons = [t("lib.del.yes"), t("lib.del.no")];
    crate::ask::ask(&w, &title, &t("lib.del.text"), &buttons, true, |i| {
        if i == 0 {
            with_app(|a| a.delete_items(ids));
        }
    });
}

/// Verbindet die Rückrufe des Fensters mit dem Zustand.
fn wire(w: &AppWindow) {
    crate::ask::wire(w);
    w.on_select_display(|i| {
        with_app(|a| a.select_display(i));
    });
    w.on_select_tile(|id| {
        with_app(|a| a.select_tile(id as u64));
    });
    w.on_activate_tile(|id| {
        with_app(|a| {
            a.select_tile(id as u64);
            a.show_now();
        });
    });
    w.on_show_now(|| {
        with_app(|a| a.show_now());
    });
    w.on_add_files(|| {
        // Dialog ohne gehaltenen Zustand öffnen (er läuft eine eigene Nachrichtenschleife).
        let files = rfd::FileDialog::new()
            .set_title(t("dialog.add_files"))
            .add_filter(t("dialog.media"), &MEDIA_EXTENSIONS)
            .add_filter(t("dialog.images"), &de_core::library::IMAGE_EXTENSIONS)
            .add_filter("GIF", &de_core::library::GIF_EXTENSIONS)
            .add_filter(t("dialog.videos"), &de_core::library::VIDEO_EXTENSIONS)
            .add_filter(t("dialog.themes"), &de_core::library::THEME_EXTENSIONS)
            .pick_files()
            .unwrap_or_default();
        if !files.is_empty() {
            with_app(|a| a.add_paths(files, None));
        }
    });
    w.on_add_folder(|| {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(t("dialog.add_folder"))
            .pick_folder()
        {
            with_app(|a| a.add_paths(Vec::new(), Some(dir)));
        }
    });
    w.on_add_slideshow(|| {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(t("dialog.add_slideshow"))
            .pick_folder()
        {
            with_app(|a| a.add_slideshow(dir));
        }
    });
    w.on_pick_foreground(|| {
        if let Some(p) = rfd::FileDialog::new()
            .set_title(t("dialog.pick_foreground"))
            .add_filter("PNG", &["png"])
            .pick_file()
        {
            with_app(|a| a.set_foreground(Some(p)));
        }
    });
    w.on_clear_foreground(|| {
        with_app(|a| a.set_foreground(None));
    });
    w.on_add_web(|text| {
        with_app(|a| a.add_web(text.as_str()));
    });
    w.on_pick_html(|| {
        if let Some(p) = rfd::FileDialog::new()
            .set_title(t("dialog.pick_html"))
            .add_filter("HTML", &["html", "htm"])
            .pick_file()
        {
            with_app(|a| a.add_web(&p.to_string_lossy()));
        }
    });
    w.on_refresh_windows(|| {
        with_app(|a| a.refresh_windows());
    });
    w.on_add_window(|i| {
        with_app(|a| a.add_window(i));
    });
    w.on_rate_changed(|| {
        with_app(|a| a.rate_changed());
    });
    w.on_pin_changed(|| {
        with_app(|a| a.pin_changed());
    });
    w.on_interval_changed(|| {
        with_app(|a| a.interval_changed());
    });
    w.on_remove_selected(|| {
        let Some(ids) = with_app(|a| a.delete_targets()) else {
            return;
        };
        confirm_delete(ids);
    });
    w.on_toggle_check(|id| {
        with_app(|a| a.toggle_check(id));
    });
    w.on_check_all(|| {
        with_app(|a| a.check_all());
    });
    w.on_clear_checks(|| {
        with_app(|a| a.clear_checks());
    });
    w.on_remove_checked(|| {
        let Some(ids) = with_app(|a| a.checked.iter().copied().collect::<Vec<u64>>()) else {
            return;
        };
        confirm_delete(ids);
    });
    w.on_toggle_fav(|id| {
        with_app(|a| a.toggle_fav(id));
    });
    w.on_filter_changed(|| {
        with_app(|a| a.filter_changed());
    });
    w.global::<crate::Vw>().on_panes_done(|| {
        with_app(|a| {
            let Some(w) = &a.window else { return };
            let g = w.global::<crate::Vw>();
            let panes = de_core::settings::Panes {
                lib_right: g.get_lib_right().round() as u32,
                lib_filter: g.get_lib_filter().round() as u32,
                dc_left: g.get_dc_left().round() as u32,
                dc_right: g.get_dc_right().round() as u32,
                right_collapsed: g.get_right_collapsed(),
            };
            if a.settings.panes != panes {
                a.settings.panes = panes;
                a.schedule_save();
            }
        });
    });
    w.global::<crate::Vw>().on_tile_done(|| {
        with_app(|a| {
            if let Some(w) = &a.window {
                let px = w
                    .global::<crate::Vw>()
                    .get_tile()
                    .round()
                    .clamp(90.0, 300.0) as u32;
                if a.settings.tile_size != px {
                    a.settings.tile_size = px;
                    a.schedule_save();
                }
            }
            // Größere Kacheln brauchen eventuell schärfere Bilder.
            a.discover_tile_resized();
        });
    });
    w.on_view_changed(|| {
        with_app(|a| {
            if let Some(w) = &a.window {
                a.settings.library_full_view = w.get_lib_full_view();
                a.schedule_save();
            }
        });
    });
    w.on_reset_filter(|| {
        with_app(|a| a.reset_filter());
    });
    w.on_placement_changed(|| {
        with_app(|a| a.placement_changed());
    });
    w.on_look_changed(|| {
        with_app(|a| a.look_changed());
    });
    w.on_theme_prop(|id, value| {
        with_app(|a| a.theme_prop(&id, &value));
    });
    w.on_theme_props_reset(|| {
        with_app(|a| a.theme_props_reset());
    });
    w.on_reset_placement(|| {
        with_app(|a| a.reset_placement());
    });
    w.on_brightness_changed(|v| {
        with_app(|a| a.brightness_changed(v));
    });
    w.on_notice_action(|| {
        with_app(|a| a.notice_action());
    });
    w.on_dismiss_notice(|| {
        with_app(|a| a.clear_notice());
    });
    w.on_grant(|key| {
        with_app(|a| a.grant(key.as_str()));
    });
    w.on_test_pattern(|key, p| {
        with_app(|a| {
            a.test_pattern(key.as_str(), p);
        });
    });
    w.on_rescan(|| {
        with_app(|a| a.rescan());
    });
    w.on_language_changed(|i| {
        with_app(|a| a.language_changed(i));
    });
    w.on_close_to_tray_changed(|v| {
        with_app(|a| a.close_to_tray_changed(v));
    });
    w.on_share_selected(|| {
        with_app(|a| a.share_selected());
    });
    w.on_edit_selected(|| {
        crate::editor::confirm_discard(|| {
            with_app(|a| a.edit_selected());
        });
    });
    w.on_fork_selected(|| {
        crate::editor::confirm_discard(|| {
            with_app(|a| a.fork_selected());
        });
    });
    let weak = w.as_weak();
    w.on_close_clicked(move || {
        let r = with_app(|a| a.close_window());
        if matches!(r, Some(slint::CloseRequestResponse::HideWindow))
            && let Some(w) = weak.upgrade()
        {
            let _ = w.hide();
        }
    });
    w.window().on_close_requested(|| {
        with_app(|a| a.close_window()).unwrap_or(slint::CloseRequestResponse::HideWindow)
    });
    wire_title_bar(w);
}

/// Abgerundete Fensterecken wie bei normalen Windows-11-Fenstern. Ohne Windows-Rahmen rundet
/// Windows sie nicht von selbst; unter Windows 10 bleibt es eckig.
fn round_corners(w: &AppWindow) {
    #[cfg(windows)]
    {
        use slint::winit_030::WinitWindowAccessor;
        use slint::winit_030::winit::platform::windows::{CornerPreference, WindowExtWindows};
        w.window().with_winit_window(|ww| {
            ww.set_corner_preference(CornerPreference::Round);
        });
    }
    #[cfg(not(windows))]
    let _ = w;
}

/// Eigene Titelleiste: Verschieben und Größe ändern übernimmt Windows (über winit), wie bei
/// einem normalen Fensterrahmen, also auch Andocken an Bildschirmränder.
fn wire_title_bar(w: &AppWindow) {
    use slint::winit_030::{WinitWindowAccessor, winit::window::ResizeDirection};
    let weak = w.as_weak();
    w.on_win_drag(move || {
        if let Some(w) = weak.upgrade() {
            w.window().with_winit_window(|ww| {
                let _ = ww.drag_window();
            });
        }
    });
    let weak = w.as_weak();
    w.on_win_minimize(move || {
        if let Some(w) = weak.upgrade() {
            w.window().set_minimized(true);
        }
    });
    let weak = w.as_weak();
    w.on_win_maximize(move || {
        if let Some(w) = weak.upgrade() {
            let m = !w.window().is_maximized();
            w.window().set_maximized(m);
            w.set_win_maximized(m);
        }
    });
    let weak = w.as_weak();
    w.on_win_resize(move |edge| {
        let dir = match edge {
            0 => ResizeDirection::East,
            1 => ResizeDirection::North,
            2 => ResizeDirection::NorthEast,
            3 => ResizeDirection::NorthWest,
            4 => ResizeDirection::South,
            5 => ResizeDirection::SouthEast,
            6 => ResizeDirection::SouthWest,
            _ => ResizeDirection::West,
        };
        if let Some(w) = weak.upgrade() {
            w.window().with_winit_window(|ww| {
                let _ = ww.drag_resize_window(dir);
            });
        }
    });
    // Maximiert über Windows (Win+Pfeil, Andocken oben): Knopfsymbol nachziehen.
    // Falls das Windows-Fenster beim Zeigen noch nicht bestand: Ecken beim ersten Ereignis runden.
    #[cfg(windows)]
    let rounded = std::cell::Cell::new(false);
    let weak = w.as_weak();
    w.window().on_winit_window_event(move |win, ev| {
        #[cfg(windows)]
        if !rounded.replace(true) {
            use slint::winit_030::WinitWindowAccessor;
            use slint::winit_030::winit::platform::windows::{CornerPreference, WindowExtWindows};
            win.with_winit_window(|ww| ww.set_corner_preference(CornerPreference::Round));
        }
        if matches!(ev, slint::winit_030::winit::event::WindowEvent::Resized(_))
            && let Some(w) = weak.upgrade()
        {
            let m = win.is_maximized();
            if w.get_win_maximized() != m {
                w.set_win_maximized(m);
            }
        }
        slint::winit_030::EventResult::Propagate
    });
}

/// Eigene Eigenschaften eines Themes (leer, wenn es sich nicht laden lässt).
fn theme_props(path: &std::path::Path) -> Vec<de_theme::model::UserProp> {
    de_theme::Package::load_theme_only(path)
        .map(|t| t.properties)
        .unwrap_or_default()
}

fn theme_prop_row(p: &de_theme::model::UserProp, set: Option<&String>) -> ThemePropRow {
    use de_theme::model::PropKind;
    let value = set
        .filter(|v| de_theme::edit::valid_prop_value(p, v))
        .cloned()
        .unwrap_or_else(|| p.default_text());
    let (kind, min, max) = match &p.kind {
        PropKind::Color { .. } => (0, 0.0, 0.0),
        PropKind::Toggle { .. } => (1, 0.0, 0.0),
        PropKind::Slider { min, max, .. } => (2, *min as f32, *max as f32),
        PropKind::Text { .. } => (3, 0.0, 0.0),
    };
    let swatch = de_theme::model::parse_color(&value)
        .map(|[r, g, b, a]| slint::Color::from_argb_u8(a, r, g, b))
        .unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0));
    ThemePropRow {
        id: p.id.clone().into(),
        label: if p.label.trim().is_empty() {
            p.id.clone()
        } else {
            p.label.clone()
        }
        .into(),
        kind,
        num: value.parse::<f32>().unwrap_or(0.0),
        value: value.into(),
        min,
        max,
        swatch,
    }
}
