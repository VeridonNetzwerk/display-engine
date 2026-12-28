// SPDX-License-Identifier: GPL-3.0-or-later
//! Theme editor: keeps the theme currently being edited, draws it with live values and transfers
//! layers and fields into the window. The actual editing is in
//! `de_theme::edit` (tested without UI).

use crate::{AppWindow, Ed, EdAsset, EdBox, EdField, EdInfo, EdLayer, EdProp, EdSwatch, PickItem};
use de_theme::arrange;
use de_theme::edit::{self, Field, FieldError, FieldKind, History};
use de_theme::model::{Layer, PropKind, Rect, parse_color};
use de_theme::{Package, Renderer};
use de_ui::i18n::{self, Lang, t, tf};
use slint::{
    ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, VecModel,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod timeline;

/// Custom template (located in the repository under `themes/systemmonitor`).
const TEMPLATE: &str = include_str!("../../../themes/systemmonitor/theme.json");

/// Width of the preview image in `.detheme`.

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Move,
    /// Handle at a corner or edge: -1 left/top, 0 none, 1 right/bottom.
    Resize(i32, i32),
    /// Angle of the mouse pointer when grabbing the rotation handle (degrees).
    Rotate(f32),
    /// Draw selection frame, starting from this point (canvas fractions).
    Band(f32, f32),
}

/// State of a dragged layer when grabbed.
#[derive(Clone, Copy)]
struct Base {
    index: usize,
    rect: Rect,
    font: Option<f32>,
    rotate: f32,
}

/// Snap distance when snapping to canvas screen pixels.
const SNAP_TOLERANCE: f32 = 8.0;

#[derive(Default, PartialEq, Eq)]
enum Picker {
    #[default]
    None,
    Sensor,
    Needle,
    Font,
    Image,
}

pub struct Editor {
    renderer: Option<Renderer>,
    path: Option<PathBuf>,
    /// Released after closing the window, loaded again when opening.
    reopen: Option<PathBuf>,
    dirty: bool,
    sel: Option<usize>,
    /// Further selected layers (multiple selection) besides `sel`.
    more: Vec<usize>,
    /// Value when grabbing a numeric field (dragging on the name).
    scrub: Option<(String, f64)>,
    /// Clipboard for layers.
    clip: Vec<de_theme::model::LayerEntry>,
    /// Selected file in the "Assets" folder (instead of a layer)
    asset_sel: Option<String>,
    hist: History,
    drag: Drag,
    /// Display shows the editor live: every new state goes here.
    feed: Option<std::sync::Arc<de_ui::theme_src::Feed>>,
    /// Last image while dragging and whether one has been skipped since.
    drag_drawn: Instant,
    drag_pending: bool,
    drag_base: Vec<Base>,
    drag_recorded: bool,
    hub: Option<de_sensors::Hub>,
    values: de_sensors::Readings,
    /// All sensors of this PC (read on first opening of the selection).
    all_sensors: Option<Vec<(String, String)>>,
    fonts: Option<Vec<String>>,
    picker: Picker,
    /// Selected range in the sensor selection (empty: all)
    picker_group: String,
    error: String,
    timer: Timer,
    /// Start of animation time and last reading of the sensors.
    started: Instant,
    tl: timeline::Timeline,
    last_read: Option<Instant>,
    videos: de_ui::theme_video::VideoLayers,
}

/// Tick of the editor timer; without animation it only draws once per second.
const TICK_MS: u64 = 50;

impl Default for Editor {
    fn default() -> Self {
        Self {
            renderer: None,
            path: None,
            reopen: None,
            dirty: false,
            sel: None,
            more: Vec::new(),
            scrub: None,
            clip: Vec::new(),
            asset_sel: None,
            hist: History::default(),
            drag: Drag::None,
            feed: None,
            drag_drawn: Instant::now(),
            drag_pending: false,
            drag_base: Vec::new(),
            drag_recorded: false,
            hub: None,
            values: Default::default(),
            all_sensors: None,
            fonts: None,
            picker: Picker::None,
            picker_group: String::new(),
            error: String::new(),
            timer: Timer::default(),
            started: Instant::now(),
            tl: Default::default(),
            last_read: None,
            videos: Default::default(),
        }
    }
}

fn german() -> bool {
    i18n::current() == Lang::De
}

/// The editor usually shows the canvas larger than its pixels: draw twice as large so that fonts
/// and edges stay sharp (at most 2560 pixels on the longer side). Quick look at the state, for the
/// tasks in the tutorial.
#[derive(Clone, Copy)]
pub(crate) struct Probe {
    pub layers: usize,
    pub sel: Option<usize>,
    /// Position and size of the selected layer (x, y, width, height).
    pub rect: (f32, f32, f32, f32),
    /// Currently being dragged.
    pub busy: bool,
}

fn sharp_scale((w, h): (u32, u32)) -> f32 {
    (2560.0 / w.max(h).max(1) as f32).clamp(1.0, 2.0)
}

pub(crate) fn to_image(img: &image::RgbaImage) -> Image {
    let buf =
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    Image::from_rgba8(buf)
}

fn sensor_label(id: &str) -> String {
    i18n::sensor_label(id)
}

/// Type of file in the theme: `image`, `font`, `video`, `audio` or `file`.
pub fn asset_kind(name: &str) -> &'static str {
    let l = name.to_lowercase();
    let ext = l.rsplit_once('.').map_or("", |(_, e)| e);
    if matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp") {
        "image"
    } else if matches!(ext, "ttf" | "otf") {
        "font"
    } else if de_theme::package::is_video_name(&l) {
        "video"
    } else if de_theme::package::is_audio_name(&l) {
        "audio"
    } else {
        "file"
    }
}

/// File size readable (B, KB, MB).
pub fn bytes_text(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
    }
}

/// Ranges of the sensor selection in display order.
pub const SENSOR_GROUPS: [&str; 10] = [
    "cpu", "gpu", "mem", "disk", "net", "fan", "cores", "game", "weather", "system",
];

/// Range of a sensor (for the structured selection).
pub fn sensor_group(id: &str) -> &'static str {
    if id.starts_with("cpu.core.") {
        "cores"
    } else if id.ends_with(".fan") || id.contains(".fan.") {
        "fan"
    } else if id.starts_with("cpu.") {
        "cpu"
    } else if id.starts_with("gpu.") {
        "gpu"
    } else if id.starts_with("mem.") {
        "mem"
    } else if id.starts_with("disk.") || id.starts_with("drive.") {
        "disk"
    } else if id.starts_with("net.") {
        "net"
    } else if id.starts_with("game.") {
        "game"
    } else if id.starts_with("weather.") {
        "weather"
    } else {
        "system"
    }
}

/// Sort key within a range: numbers by size (core 2 before core 10).
fn sensor_order(id: &str) -> (String, u32, String) {
    let parts: Vec<&str> = id.split('.').collect();
    match parts.iter().position(|p| p.parse::<u32>().is_ok()) {
        Some(i) => (
            parts[..i].join("."),
            parts[i].parse().unwrap_or(0),
            parts[i + 1..].join("."),
        ),
        None => (id.to_string(), 0, String::new()),
    }
}

fn kind_label(kind: &str) -> String {
    t(&format!("ed.kind.{kind}"))
}

/// Folder for custom themes: `Documents\Display Engine\Themes`. With a separate settings folder
/// (`DISPLAY_ENGINE_CONFIG_DIR`, portable or for tests) it is located there.
pub fn themes_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DISPLAY_ENGINE_CONFIG_DIR") {
        return Some(PathBuf::from(p).join("Themes"));
    }
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{
            FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        };
        unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            return s.map(|s| PathBuf::from(s).join("Display Engine").join("Themes"));
        }
    }
    #[allow(unreachable_code)]
    None
}

/// File name from a theme name (without forbidden characters).
pub fn file_stem_for(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() {
        "Theme".into()
    } else {
        s.chars().take(80).collect()
    }
}

impl Editor {
    pub(crate) fn probe(&self) -> Probe {
        let rect = self
            .sel
            .and_then(|i| self.pkg()?.theme.layers.get(i))
            .map(|l| edit::rect_of(l));
        Probe {
            layers: self.pkg().map_or(0, |p| p.theme.layers.len()),
            sel: self.sel.filter(|_| rect.is_some()),
            rect: rect.map_or_else(Default::default, |r| (r.x, r.y, r.w, r.h)),
            busy: self.drag != Drag::None,
        }
    }

    pub fn has_theme(&self) -> bool {
        self.renderer.is_some()
    }

    pub fn dirty(&self) -> bool {
        self.renderer.is_some() && self.dirty
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn name(&self) -> String {
        self.pkg()
            .map(|p| p.theme.meta.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| t("ed.unnamed"))
    }

    fn pkg(&self) -> Option<&Package> {
        self.renderer.as_ref().map(|r| r.package())
    }

    /// The open theme (for the export).
    pub fn package(&self) -> Option<&Package> {
        self.pkg()
    }

    fn pkg_mut(&mut self) -> Option<&mut Package> {
        self.renderer.as_mut().map(|r| r.package_mut())
    }

    // ------------------------------------------------------------ Load & New

    fn load(&mut self, pkg: Package, path: Option<PathBuf>, w: Option<&AppWindow>) {
        self.reopen = None;
        let mut r = Renderer::new(pkg, german());
        r.set_show_all(true);
        r.clear_history();
        self.renderer = Some(r);
        self.path = path;
        self.dirty = false;
        self.sel = None;
        self.asset_sel = None;
        self.hist.clear();
        self.error.clear();
        if let Some(w) = w {
            self.read_sensors();
            self.push_all(w);
        }
    }

    /// New empty theme. `display`: catalog ID of the display it is made for.
    pub fn new_blank(&mut self, width: u32, height: u32, display: &str, w: Option<&AppWindow>) {
        let mut theme = edit::blank(width, height, &t("ed.new_name"));
        theme.meta.display = display.into();
        let pkg = Package {
            theme,
            assets: BTreeMap::new(),
        };
        self.load(pkg, None, w);
    }

    /// "Made for": remember the display and set the canvas to its full image memory (orientation as
    /// before, landscape or portrait). Layers are fractions and adapt.
    fn made_for(&mut self, id: &str, w: &AppWindow) {
        let sel = self.sel;
        let Some(p) = self.pkg_mut() else { return };
        let mut theme = p.theme.clone();
        if edit::set_field(&mut theme, None, "display", id).is_err() {
            return;
        }
        if let Some(m) = catalog().models().iter().find(|m| m.id == id) {
            let (a, b) = (m.framebuffer.width, m.framebuffer.height);
            let (long, short) = (a.max(b), a.min(b));
            let landscape = theme.canvas.width >= theme.canvas.height;
            let (cw, ch) = if landscape {
                (long, short)
            } else {
                (short, long)
            };
            theme.canvas.width = cw;
            theme.canvas.height = ch;
        }
        let before = std::mem::replace(&mut p.theme, theme);
        self.hist.record(&before, sel, None);
        self.push_header(w);
        self.changed(w);
        self.push_fields(w);
    }

    pub fn template(&mut self, w: Option<&AppWindow>) {
        let mut files = BTreeMap::new();
        files.insert("theme.json".to_string(), TEMPLATE.as_bytes().to_vec());
        match Package::from_files(files) {
            Ok(p) => self.load(p, None, w),
            Err(e) => self.error = e.to_string(),
        }
    }

    /// Opens `.detheme` or a folder with `theme.json`. Returns the error text.
    pub fn open(&mut self, path: &Path, w: Option<&AppWindow>) -> Result<(), String> {
        let dir = if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("theme.json"))
        {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let pkg = Package::load(dir).map_err(|e| e.to_string())?;
        // Folder themes are saved into a new `.detheme` file.
        let file = (!dir.is_dir()).then(|| dir.to_path_buf());
        self.load(pkg, file, w);
        Ok(())
    }

    // ------------------------------------------------------------ Saving

    fn preview_png(&mut self) -> Option<Vec<u8>> {
        let values = self.values.clone();
        let r = self.renderer.as_mut()?;
        // The preview is stored in the file and is shared: never write your own song into it.
        r.set_media(Some(de_sensors::media::NowPlaying::demo()));
        // Graphs with a gradient instead of an empty area.
        let sensors = r.sensors();
        de_ui::share_pack::warm(r, &sensors);
        let img = r.redraw(&values, &de_theme::clock::now());
        r.set_media(None);
        r.clear_history();
        Some(de_theme::preview_png(&img))
    }

    /// Saves to `path` (`.detheme`). Unused files are removed beforehand.
    pub fn save_to(&mut self, path: &Path, w: Option<&AppWindow>) -> Result<(), String> {
        let preview = self.preview_png();
        let pkg = self.pkg_mut().ok_or_else(|| "kein Theme".to_string())?;
        edit::prune_assets(pkg);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let pkg = self.pkg().expect("checked");
        pkg.save_with_preview(path, preview.as_deref())
            .map_err(|e| e.to_string())?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        if let Some(w) = w {
            self.push_header(w);
            self.push_assets(w);
        }
        Ok(())
    }

    // ------------------------------------------------------------ Sensors & drawing

    fn read_sensors(&mut self) {
        let Some(r) = &self.renderer else { return };
        let ids = r.sensors();
        let hub = self.hub.get_or_insert_with(de_sensors::Hub::new);
        if !ids.is_empty() {
            self.values = hub.read(&ids);
        }
    }

    /// Once per second, as long as the editor is visible: read values and redraw.
    pub fn tick(&mut self, w: &AppWindow) {
        if w.get_tab() != 4 || self.renderer.is_none() || !w.window().is_visible() {
            return;
        }
        if self.drag != Drag::None {
            // Catch up on frames skipped while dragging.
            if self.drag_pending {
                self.redraw(w);
            }
            return;
        }
        if self.tl_step(w) {
            return;
        }
        let due = self
            .last_read
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
        // Held timeline: only carry the values forward.
        let animated = !self.tl.open && self.renderer.as_ref().is_some_and(|r| r.animated());
        if !due && !animated {
            return;
        }
        if due {
            self.read_sensors();
            self.last_read = Some(Instant::now());
        }
        let values = self.values.clone();
        let secs = self.preview_secs();
        let elapsed = self.started.elapsed();
        if let Some(r) = self.renderer.as_mut() {
            r.set_german(german());
            r.set_scale(sharp_scale(r.size()));
            r.set_anim_time(secs);
            self.videos.sync(r);
            self.videos.update(r, elapsed);
            let img = if due {
                r.render(&values, &de_theme::clock::now())
            } else {
                r.redraw(&values, &de_theme::clock::now())
            };
            w.global::<Ed>().set_canvas(to_image(&img));
        }
    }

    pub fn start_timer(&self) {
        self.timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(TICK_MS),
            || {
                crate::app::with_app(|a| a.editor_tick());
            },
        );
    }

    pub fn stop_timer(&self) {
        self.timer.stop();
    }

    fn redraw(&mut self, w: &AppWindow) {
        let values = self.values.clone();
        let secs = self.preview_secs();
        let dragging = self.drag != Drag::None;
        if let Some(r) = self.renderer.as_mut() {
            r.set_german(german());
            // While dragging without oversampling: the image should follow the mouse.
            let scale = if dragging { 1.0 } else { sharp_scale(r.size()) };
            r.set_scale(scale);
            r.set_anim_time(secs);
            self.videos.sync(r);
            let img = r.redraw(&values, &de_theme::clock::now());
            w.global::<Ed>().set_canvas(to_image(&img));
            if let Some(feed) = &self.feed {
                feed.push(r.package());
            }
        }
        self.drag_drawn = Instant::now();
        self.drag_pending = false;
    }

    /// Redraw while dragging, at most 30 times per second: otherwise the mouse movements pile up
    /// and the image lags behind.
    fn redraw_dragging(&mut self, w: &AppWindow) {
        if self.drag_drawn.elapsed() < Duration::from_millis(33) {
            self.drag_pending = true;
        } else {
            self.redraw(w);
        }
    }

    /// Keep the display live (`None` stops it); provides the source for the display.
    pub fn set_live(&mut self, on: bool) -> Option<std::sync::Arc<de_ui::theme_src::Feed>> {
        self.feed = on
            .then(|| self.pkg())
            .flatten()
            .map(|p| std::sync::Arc::new(de_ui::theme_src::Feed::new(p)));
        self.feed.clone()
    }

    // ------------------------------------------------------------ Transfer into the window

    /// Window closed: free memory. A saved theme is reloaded on the next opening; unsaved changes
    /// stay in memory.
    pub fn suspend(&mut self) {
        self.hub = None;
        self.fonts = None;
        self.all_sensors = None;
        self.values.clear();
        if self.renderer.is_some() && !self.dirty {
            self.reopen = self.path.clone();
            self.renderer = None;
            self.hist.clear();
        }
    }

    /// Discard changes: a saved theme is reloaded from the disk on the next display, one never
    /// saved is closed.
    pub fn discard(&mut self) {
        self.reopen = self.path.clone();
        self.renderer = None;
        self.hist.clear();
        self.dirty = false;
        self.sel = None;
        self.more.clear();
    }

    pub fn push_all(&mut self, w: &AppWindow) {
        if self.renderer.is_none()
            && let Some(p) = self.reopen.take()
        {
            let sel = self.sel;
            if self.open(&p, None).is_ok() {
                self.sel = sel.filter(|&i| self.pkg().is_some_and(|k| i < k.theme.layers.len()));
                self.read_sensors();
            }
        }
        let ed = w.global::<Ed>();
        ed.set_has_theme(self.renderer.is_some());
        self.push_header(w);
        self.push_layers(w);
        self.push_assets(w);
        self.push_fields(w);
        self.push_sel(w);
        self.redraw(w);
    }

    /// “Assets” folder: all files in the theme, with type, size and whether they are used.
    fn push_assets(&mut self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        let Some(p) = self.pkg() else {
            ed.set_assets(ModelRc::default());
            ed.set_asset_sel("".into());
            return;
        };
        let uses = edit::asset_uses(p);
        let rows: Vec<EdAsset> = p
            .assets
            .iter()
            .map(|(k, v)| {
                let used = uses.get(k).copied().unwrap_or(0);
                EdAsset {
                    key: k.clone().into(),
                    name: k.trim_start_matches("assets/").into(),
                    sub: if used == 0 {
                        t("ed.asset.unused")
                    } else {
                        bytes_text(v.len())
                    }
                    .into(),
                    kind: asset_kind(k).into(),
                    used: used > 0,
                }
            })
            .collect();
        let gone = self
            .asset_sel
            .as_ref()
            .is_some_and(|k| !p.assets.contains_key(k));
        ed.set_assets(ModelRc::new(VecModel::from(rows)));
        if gone {
            self.asset_sel = None;
            ed.set_asset_sel("".into());
        } else if self.asset_sel.is_some() {
            self.push_asset_detail(w);
        }
    }

    /// Properties of the selected file: preview and details.
    fn push_asset_detail(&self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        let Some((key, bytes, uses)) = self.asset_sel.as_ref().and_then(|k| {
            let p = self.pkg()?;
            let uses = edit::asset_uses(p).get(k).copied().unwrap_or(0);
            Some((k.clone(), p.assets.get(k)?, uses))
        }) else {
            ed.set_asset_sel("".into());
            return;
        };
        let kind = asset_kind(&key);
        let name = key.trim_start_matches("assets/").to_string();
        let mut rows = vec![
            EdInfo {
                label: t("ed.asset.name").into(),
                value: name.clone().into(),
            },
            EdInfo {
                label: t("ed.asset.kind").into(),
                value: t(&format!("ed.asset.k.{kind}")).into(),
            },
        ];
        let mut has_image = false;
        if kind == "image"
            && let Ok(img) = image::load_from_memory(bytes)
        {
            rows.push(EdInfo {
                label: t("ed.asset.dims").into(),
                value: format!("{} × {} px", img.width(), img.height()).into(),
            });
            // Preview downscaled, so large images don't slow down the interface.
            let small = img.thumbnail(640, 640).to_rgba8();
            ed.set_asset_aspect(small.width() as f32 / small.height().max(1) as f32);
            ed.set_asset_image(to_image(&small));
            has_image = true;
        }
        rows.push(EdInfo {
            label: t("ed.asset.bytes").into(),
            value: bytes_text(bytes.len()).into(),
        });
        rows.push(EdInfo {
            label: t("ed.asset.used").into(),
            value: if uses == 0 {
                t("ed.asset.unused")
            } else {
                tf("ed.asset.used_n", &[("n", &uses.to_string())])
            }
            .into(),
        });
        ed.set_asset_has_image(has_image);
        ed.set_asset_unused(uses == 0);
        ed.set_asset_rows(ModelRc::new(VecModel::from(rows)));
        ed.set_fields_title(name.into());
        ed.set_asset_sel(key.into());
    }

    /// Select a file in the “Assets” folder (raises the layer selection).
    pub fn select_asset(&mut self, key: &str, w: &AppWindow) {
        if !self.pkg().is_some_and(|p| p.assets.contains_key(key)) {
            return;
        }
        self.sel = None;
        self.hist.seal();
        self.error.clear();
        self.asset_sel = Some(key.to_string());
        self.push_sel(w);
        self.push_header(w);
        self.push_asset_detail(w);
    }

    /// Insert the selected image from “Assets” as a new image layer.
    pub fn asset_to_layer(&mut self, w: &AppWindow) {
        let Some(key) = self.asset_sel.clone() else {
            return;
        };
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        match edit::add_image_layer(p, &key) {
            Ok(i) => {
                self.changed(w);
                self.select(i as i32, w);
            }
            Err(e) => {
                self.error = if e == "layers" {
                    t("ed.err.full")
                } else {
                    t("ed.err.image")
                };
                self.push_header(w);
            }
        }
    }

    fn push_header(&self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        let Some(p) = self.pkg() else { return };
        let c = &p.theme.canvas;
        ed.set_aspect(c.width as f32 / c.height.max(1) as f32);
        ed.set_width_px(c.width as i32);
        ed.set_height_px(c.height as i32);
        ed.set_size_text(format!("{} × {}", c.width, c.height).into());
        ed.set_name(p.theme.meta.name.clone().into());
        ed.set_file(
            self.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
                .into(),
        );
        ed.set_dirty(self.dirty);
        ed.set_can_undo(self.hist.can_undo());
        ed.set_can_redo(self.hist.can_redo());
        ed.set_error(self.error.clone().into());
    }

    fn layer_title(l: &Layer) -> String {
        match l {
            Layer::Sensor { sensor, .. }
            | Layer::Bar { sensor, .. }
            | Layer::Ring { sensor, .. }
            | Layer::Graph { sensor, .. } => sensor_label(sensor),
            Layer::Clock { .. } => t(&format!("ed.opt.{}", edit::layer_detail(l))),
            Layer::Text { text, .. } if text.trim().is_empty() => "–".into(),
            Layer::Model { src, .. } if src.starts_with(de_theme::mesh::BUILTIN) => {
                t(&format!("ed.opt.{}", edit::layer_detail(l)))
            }
            _ => edit::layer_detail(l),
        }
    }

    fn push_layers(&self, w: &AppWindow) {
        let Some(p) = self.pkg() else {
            w.global::<Ed>().set_layers(ModelRc::default());
            return;
        };
        let (cw, ch) = (p.theme.canvas.width as f32, p.theme.canvas.height as f32);
        // Topmost layer first, as in image programs.
        let rows: Vec<EdLayer> = p
            .theme
            .layers
            .iter()
            .enumerate()
            .rev()
            .map(|(i, l)| {
                let r = edit::rect_of(l);
                EdLayer {
                    index: i as i32,
                    title: if l.fx.name.trim().is_empty() {
                        Self::layer_title(l)
                    } else {
                        l.fx.name.clone()
                    }
                    .into(),
                    sub: format!(
                        "{} × {} px",
                        (r.w * cw).round() as i32,
                        (r.h * ch).round() as i32
                    )
                    .into(),
                    kind: kind_label(edit::kind_of(l)).into(),
                    key: edit::kind_of(l).into(),
                    selected: self.sel == Some(i) || self.more.contains(&i),
                    hidden: l.fx.hidden,
                }
            })
            .collect();
        w.global::<Ed>()
            .set_layers(ModelRc::new(VecModel::from(rows)));
    }

    fn ui_field(&self, f: Field) -> EdField {
        let label = if f.kind == FieldKind::Model {
            t("ed.f.model")
        } else {
            t(&format!("ed.f.{}", f.key))
        };
        let unit = match f.key {
            "x" | "y" | "w" | "h" | "radius" | "thickness" | "size" => "px",
            "refresh" => "ms",
            "width" | "height" => "px",
            "fx_opacity" | "fx_amount" | "audio_volume" => "%",
            "fx_rotate" | "rx" | "ry" | "rz" => "°",
            "spin" => "s",
            "fx_border_width" | "fx_line_width" => "px",
            "fx_period" => "s",
            _ => "",
        };
        let props = self
            .pkg()
            .map(|p| p.theme.properties.as_slice())
            .unwrap_or(&[]);
        let kind = match f.kind {
            FieldKind::Text => 0,
            FieldKind::Number => 1,
            FieldKind::Bool => 2,
            FieldKind::Choice if f.key == "sensor" || f.key == "fx_rotate_from" => 7,
            FieldKind::Choice => 3,
            FieldKind::Color => 4,
            FieldKind::Image => 5,
            FieldKind::Font => 6,
            FieldKind::Video => 8,
            FieldKind::Audio => 9,
            FieldKind::Model => 10,
        };
        let labels: Vec<slint::SharedString> = f
            .options
            .iter()
            .map(|o| {
                if f.key == "fx_anim" {
                    t(&format!("ed.anim.{o}"))
                } else if f.key == "display" {
                    display_label(o)
                } else if f.key.ends_with("_from") || f.key == "fx_show_if" {
                    if o == edit::NO_LINK {
                        t("ed.link.none")
                    } else if o == de_theme::model::COVER_COLOR
                        || de_theme::model::SHOW_IF_BUILTIN.contains(&o.as_str())
                    {
                        t(&format!("ed.link.{}", o.replace('.', "_")))
                    } else {
                        props
                            .iter()
                            .find(|p| p.id == *o)
                            .map(prop_title)
                            .unwrap_or_else(|| o.clone())
                    }
                } else {
                    t(&format!("ed.opt.{o}"))
                }
                .into()
            })
            .collect();
        let index = f
            .options
            .iter()
            .position(|o| *o == f.value)
            .map_or(0, |i| i as i32);
        let swatch = parse_color(&f.value)
            .map(|[r, g, b, a]| slint::Color::from_argb_u8(a, r, g, b))
            .unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0));
        let shown = match kind {
            7 if f.value.is_empty() => t("ed.link.none"),
            7 if de_theme::model::CLOCK_NEEDLES.contains(&f.value.as_str()) => {
                needle_label(&f.value)
            }
            7 => {
                let v = self
                    .values
                    .get(&f.value)
                    .zip(de_sensors::unit_of(&f.value))
                    .map(|(v, u)| format!("  ·  {}", de_sensors::format(*v, u, german())))
                    .unwrap_or_default();
                format!("{}{v}", sensor_label(&f.value))
            }
            6 if f.value.starts_with("assets/") => {
                format!(
                    "{}: {}",
                    t("ed.font_file"),
                    f.value.trim_start_matches("assets/")
                )
            }
            9 if f.value.is_empty() => t("ed.audio.none"),
            5 | 8 | 9 | 10 => f.value.trim_start_matches("assets/").to_string(),
            _ => f.value.clone(),
        };
        let options: Vec<slint::SharedString> = f.options.iter().map(|o| o.into()).collect();
        EdField {
            key: f.key.into(),
            label: label.into(),
            kind,
            value: f.value.into(),
            options: ModelRc::new(VecModel::from(options)),
            labels: ModelRc::new(VecModel::from(labels)),
            index,
            swatch,
            shown: shown.into(),
            unit: unit.into(),
        }
    }

    fn sensor_ids(&mut self) -> Vec<String> {
        self.all_sensors_list()
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn all_sensors_list(&mut self) -> &Vec<(String, String)> {
        if self.all_sensors.is_none() {
            let hub = self.hub.get_or_insert_with(de_sensors::Hub::new);
            let list = hub
                .list()
                .into_iter()
                .map(|s| {
                    let l = i18n::lookup(&format!("sensor.{}", s.id)).unwrap_or(if german() {
                        s.label_de
                    } else {
                        s.label_en
                    });
                    (s.id, l)
                })
                .collect();
            self.all_sensors = Some(list);
        }
        self.all_sensors.as_ref().expect("gesetzt")
    }

    fn push_fields(&mut self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        let Some(p) = self.pkg() else {
            ed.set_fields(ModelRc::default());
            return;
        };
        let mut theme = p.theme.clone();
        theme.layers = theme.layers.iter().map(|l| self.seen(l)).collect();
        let (title, fields) = match self.sel.and_then(|i| theme.layers.get(i)) {
            Some(l) => {
                let sensors = self.sensor_ids();
                (
                    kind_label(edit::kind_of(l)),
                    edit::layer_fields(l, &theme.canvas, &sensors),
                )
            }
            None => {
                let mut f = edit::canvas_fields(&theme);
                // “Made for” before width and height
                let at = f.iter().position(|x| x.key == "width").unwrap_or(f.len());
                f.insert(at, display_field(&theme));
                (t("ed.theme_title"), f)
            }
        };
        let rows: Vec<EdField> = fields.into_iter().map(|f| self.ui_field(f)).collect();
        let count = self.selection().len();
        let title = if count > 1 {
            tf("ed.multi", &[("n", &count.to_string())])
        } else {
            title
        };
        ed.set_fields_title(title.into());
        ed.set_fields(ModelRc::new(VecModel::from(rows)));
        let fx: Vec<EdField> = match self.sel.and_then(|i| theme.layers.get(i)) {
            Some(e) => edit::fx_fields(e, &theme.properties, &theme.canvas)
                .into_iter()
                .map(|f| self.ui_field(f))
                .collect(),
            None => Vec::new(),
        };
        ed.set_fx_fields(ModelRc::new(VecModel::from(fx)));
        let props: Vec<EdProp> = theme
            .properties
            .iter()
            .enumerate()
            .map(|(i, p)| ed_prop(i, p))
            .collect();
        ed.set_props(ModelRc::new(VecModel::from(props)));
    }

    /// Create a custom property (`kind`: color, toggle, slider, text).
    pub fn add_prop(&mut self, kind: &str, w: &AppWindow) {
        let Some(p) = self.pkg_mut() else { return };
        let mut theme = p.theme.clone();
        let label = t(&format!("ed.prop.kind.{kind}"));
        if edit::add_prop(&mut theme, kind, &label).is_none() {
            return;
        }
        let before = std::mem::replace(&mut p.theme, theme);
        self.hist.record(&before, self.sel, None);
        self.changed(w);
        self.push_fields(w);
    }

    pub fn remove_prop(&mut self, i: usize, w: &AppWindow) {
        let Some(p) = self.pkg_mut() else { return };
        let mut theme = p.theme.clone();
        edit::remove_prop(&mut theme, i);
        let before = std::mem::replace(&mut p.theme, theme);
        self.hist.record(&before, self.sel, None);
        self.changed(w);
        self.push_fields(w);
    }

    pub fn set_prop(&mut self, i: usize, key: &str, value: &str, refresh: bool, w: &AppWindow) {
        let Some(p) = self.pkg_mut() else { return };
        let mut theme = p.theme.clone();
        match edit::set_prop(&mut theme, i, key, value) {
            Ok(()) => {
                let before = std::mem::replace(&mut p.theme, theme);
                self.hist.record(&before, self.sel, Some("prop"));
                self.error.clear();
                self.changed(w);
                // Don't rebuild text and numbers while typing (otherwise the cursor wouldn't stay
                // put).
                if refresh {
                    self.push_fields(w);
                }
            }
            Err(e) => {
                self.error = t(match e {
                    FieldError::Color => "ed.err.prop_color",
                    FieldError::Range => "ed.err.prop_range",
                    _ => "ed.err.prop_number",
                });
                self.push_header(w);
            }
        }
    }

    /// Frame of a layer in the editor: for text, where the font actually sits (with some padding),
    /// otherwise the rectangle of the layer.
    fn shown_rect(&self, i: usize) -> Option<de_theme::model::Rect> {
        let l = self.pkg()?.theme.layers.get(i)?;
        let base = edit::rect_of(&self.seen(l));
        let Some(t) = self.renderer.as_ref().and_then(|r| r.text_box(i)) else {
            return Some(base);
        };
        let (cw, ch) = self.renderer.as_ref().map_or((1, 1), |r| r.size());
        let (px, py) = (3.0 / cw.max(1) as f32, 3.0 / ch.max(1) as f32);
        Some(de_theme::model::Rect {
            x: t.x - px,
            y: t.y - py,
            w: t.w + 2.0 * px,
            h: t.h + 2.0 * py,
        })
    }

    /// Topmost layer under the point (text only where its font sits).
    fn layer_at(&self, fx: f32, fy: f32) -> Option<usize> {
        let n = self.pkg()?.theme.layers.len();
        (0..n).rev().find(|&i| {
            self.shown_rect(i)
                .is_some_and(|r| fx >= r.x && fx <= r.x + r.w && fy >= r.y && fy <= r.y + r.h)
        })
    }

    /// All selected layers in drawing order.
    fn selection(&self) -> Vec<usize> {
        let n = self.pkg().map_or(0, |p| p.theme.layers.len());
        let mut v: Vec<usize> = self.sel.iter().chain(&self.more).copied().collect();
        v.retain(|&i| i < n);
        v.sort_unstable();
        v.dedup();
        v
    }

    fn set_selection(&mut self, all: Vec<usize>) {
        self.sel = all.last().copied();
        self.more = all;
        self.more.pop();
    }

    fn boxed(r: Rect) -> EdBox {
        EdBox {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        }
    }

    fn push_sel(&self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        // The frame under the mouse only applies until the next change.
        ed.set_hover_on(false);
        let rect = self.sel.and_then(|i| self.shown_rect(i));
        match rect {
            Some(r) => {
                ed.set_sel(self.sel.map_or(-1, |i| i as i32));
                ed.set_sel_x(r.x);
                ed.set_sel_y(r.y);
                ed.set_sel_w(r.w);
                ed.set_sel_h(r.h);
            }
            None => ed.set_sel(-1),
        }
        let others: Vec<EdBox> = self
            .selection()
            .into_iter()
            .filter(|&i| Some(i) != self.sel)
            .filter_map(|i| self.shown_rect(i).map(Self::boxed))
            .collect();
        ed.set_sel_count(self.selection().len() as i32);
        ed.set_extra(ModelRc::new(VecModel::from(others)));
        ed.set_can_paste(!self.clip.is_empty());
    }

    fn changed(&mut self, w: &AppWindow) {
        self.dirty = true;
        self.redraw(w);
        self.push_layers(w);
        self.push_assets(w);
        self.push_sel(w);
        self.push_header(w);
        self.push_timeline(w);
    }

    /// Only re-transfer the selection (without changing the theme).
    fn reselected(&mut self, w: &AppWindow) {
        self.asset_sel = None;
        w.global::<Ed>().set_asset_sel("".into());
        self.hist.seal();
        self.error.clear();
        self.push_layers(w);
        self.push_fields(w);
        self.push_sel(w);
        self.push_header(w);
        self.push_timeline(w);
    }

    // ------------------------------------------------------------ Editing

    pub fn select(&mut self, idx: i32, w: &AppWindow) {
        let n = self.pkg().map_or(0, |p| p.theme.layers.len());
        self.sel = (idx >= 0 && (idx as usize) < n).then_some(idx as usize);
        self.more.clear();
        self.reselected(w);
    }

    /// Ctrl/Shift + click: add or remove a layer from the selection.
    pub fn toggle(&mut self, idx: i32, w: &AppWindow) {
        let Ok(i) = usize::try_from(idx) else { return };
        let mut all = self.selection();
        match all.iter().position(|&x| x == i) {
            Some(at) => {
                all.remove(at);
                self.set_selection(all);
            }
            None => {
                all.retain(|&x| x != i);
                all.push(i);
                self.set_selection(all);
            }
        }
        self.reselected(w);
    }

    fn bases(&self) -> Vec<Base> {
        let Some(p) = self.pkg() else {
            return Vec::new();
        };
        self.selection()
            .into_iter()
            .filter_map(|i| {
                p.theme.layers.get(i).map(|l| Base {
                    index: i,
                    rect: edit::rect_of(l),
                    font: edit::font_size(l),
                    rotate: l.fx.rotate,
                })
            })
            .collect()
    }

    pub fn press(&mut self, fx: f32, fy: f32, add: bool, w: &AppWindow) {
        if self.pkg().is_none() {
            return;
        }
        let hit = self.layer_at(fx, fy);
        self.drag_recorded = false;
        if add {
            match hit {
                Some(i) => {
                    self.toggle(i as i32, w);
                    self.drag = Drag::None;
                }
                None => self.drag = Drag::Band(fx, fy),
            }
            return;
        }
        // The selection stays grabbed if the point lies within it (even if another layer lies above
        // it). This lets you move hidden and multiple layers.
        let inside = self.selection().into_iter().any(|i| {
            self.shown_rect(i)
                .is_some_and(|r| fx >= r.x && fx <= r.x + r.w && fy >= r.y && fy <= r.y + r.h)
        });
        if !inside {
            self.select(hit.map_or(-1, |i| i as i32), w);
            // On the background image, drag a selection frame instead of moving it.
            let background = hit.is_none_or(|i| {
                self.pkg().is_some_and(|p| {
                    let r = edit::rect_of(&p.theme.layers[i]);
                    r.w >= 0.99 && r.h >= 0.99
                })
            });
            if background {
                self.drag = Drag::Band(fx, fy);
                return;
            }
        }
        self.drag = Drag::Move;
        self.drag_base = self.bases();
    }

    pub fn resize_start(&mut self, hx: i32, hy: i32) {
        self.drag = Drag::Resize(hx, hy);
        self.drag_base = self.bases();
        self.drag_recorded = false;
    }

    /// Angle of the point around the center of the chosen layer: 0 at the top, clockwise.
    fn angle_at(&self, fx: f32, fy: f32) -> Option<f32> {
        let p = self.pkg()?;
        let r = edit::rect_of(p.theme.layers.get(self.sel?)?);
        let (cw, ch) = (p.theme.canvas.width as f32, p.theme.canvas.height as f32);
        let dx = (fx - r.x - r.w / 2.0) * cw;
        let dy = (fy - r.y - r.h / 2.0) * ch;
        Some(dx.atan2(-dy).to_degrees())
    }

    pub fn rotate_start(&mut self, fx: f32, fy: f32) {
        if let Some(a) = self.angle_at(fx, fy) {
            self.drag = Drag::Rotate(a);
            self.drag_base = self.bases();
            self.drag_recorded = false;
        }
    }

    /// Before the first change of a track, record the state for "Undo".
    fn record_drag(&mut self) {
        if !self.drag_recorded {
            self.record();
            self.drag_recorded = true;
        }
    }

    pub fn rotate_to(&mut self, fx: f32, fy: f32, free: bool, w: &AppWindow) {
        let Drag::Rotate(start) = self.drag else {
            return;
        };
        let (Some(now), Some(i)) = (self.angle_at(fx, fy), self.sel) else {
            return;
        };
        let Some(base) = self.drag_base.iter().find(|b| b.index == i).copied() else {
            return;
        };
        let mut deg = base.rotate + now - start;
        if !free {
            deg = (deg / 15.0).round() * 15.0;
        }
        deg = (deg + 180.0).rem_euclid(360.0) - 180.0;
        self.record_drag();
        let Some(p) = self.pkg_mut() else { return };
        if let Some(l) = p.theme.layers.get_mut(i) {
            l.fx.rotate = deg.round();
        }
        self.dirty = true;
        self.redraw(w);
    }

    pub fn drag_to(
        &mut self,
        dx: f32,
        dy: f32,
        snap: bool,
        shift: bool,
        view_scale: f32,
        w: &AppWindow,
    ) {
        if let Drag::Band(x0, y0) = self.drag {
            let band = Rect {
                x: x0.min(x0 + dx),
                y: y0.min(y0 + dy),
                w: dx.abs(),
                h: dy.abs(),
            };
            let ed = w.global::<Ed>();
            ed.set_band(Self::boxed(band));
            ed.set_band_on(true);
            return;
        }
        if matches!(self.drag, Drag::None | Drag::Rotate(_)) || self.drag_base.is_empty() {
            return;
        }
        if !self.drag_recorded && dx.abs() < 1e-4 && dy.abs() < 1e-4 {
            return;
        }
        self.record_drag();
        let bases = self.drag_base.clone();
        let mode = self.drag;
        let Some(p) = self.pkg() else { return };
        let canvas = p.theme.canvas.clone();
        let (cw, ch) = (canvas.width as f32, canvas.height as f32);
        let others: Vec<Rect> = p
            .theme
            .layers
            .iter()
            .enumerate()
            .filter(|(i, l)| !l.fx.hidden && !bases.iter().any(|b| b.index == *i))
            .map(|(_, l)| edit::rect_of(l))
            .collect();
        // Grab radius in canvas pixels, the same distance on screen regardless of zoom.
        let tolerance = SNAP_TOLERANCE / view_scale.max(0.05);
        let px = |v: f32, extent: f32| (v * extent).round() / extent;
        let mut guides = arrange::Snap::default();
        let new: Vec<(Base, Rect)> = match mode {
            Drag::Move => {
                let (mut dx, mut dy) = (dx, dy);
                // Shift: only horizontal or vertical.
                if shift {
                    if (dx * cw).abs() >= (dy * ch).abs() {
                        dy = 0.0;
                    } else {
                        dx = 0.0;
                    }
                }
                let rects: Vec<Rect> = bases.iter().map(|b| b.rect).collect();
                if snap && let Some(b) = arrange::bounds(&rects) {
                    let (x, y) = (b.x + dx, b.y + dy);
                    guides = arrange::snap_lines(
                        &[x, x + b.w / 2.0, x + b.w],
                        &[y, y + b.h / 2.0, y + b.h],
                        &others,
                        &canvas,
                        tolerance,
                    );
                    dx += guides.dx;
                    dy += guides.dy;
                }
                bases
                    .iter()
                    .map(|b| {
                        let mut r = edit::moved(b.rect, dx, dy, &canvas, false);
                        r.x = px(r.x, cw);
                        r.y = px(r.y, ch);
                        (*b, r)
                    })
                    .collect()
            }
            Drag::Resize(hx, hy) => {
                let i = self.sel.unwrap_or_default();
                let Some(b) = bases.iter().find(|b| b.index == i).copied() else {
                    return;
                };
                let (mut dx, mut dy) = (dx, dy);
                if snap && !shift {
                    let r = arrange::resize_handle(b.rect, (hx, hy), dx, dy, &canvas, false);
                    let ex: &[f32] = match hx {
                        -1 => &[r.x],
                        1 => &[r.x + r.w],
                        _ => &[],
                    };
                    let ey: &[f32] = match hy {
                        -1 => &[r.y],
                        1 => &[r.y + r.h],
                        _ => &[],
                    };
                    guides = arrange::snap_lines(ex, ey, &others, &canvas, tolerance);
                    dx += guides.dx;
                    dy += guides.dy;
                }
                let mut r = arrange::resize_handle(b.rect, (hx, hy), dx, dy, &canvas, shift);
                (r.x, r.y) = (px(r.x, cw), px(r.y, ch));
                (r.w, r.h) = (px(r.w, cw), px(r.h, ch));
                vec![(b, r)]
            }
            _ => return,
        };
        let scale_font =
            !self.recording() && matches!(mode, Drag::Resize(hx, hy) if hx != 0 && hy != 0);
        let Some(p) = self.pkg_mut() else { return };
        for (b, r) in new {
            let Some(l) = p.theme.layers.get_mut(b.index) else {
                continue;
            };
            *edit::rect_mut(l) = r;
            // Corner handle: the text grows along with it, as expected from scaling.
            if scale_font && let Some(size) = b.font {
                edit::set_font_size(l, (size * r.h / b.rect.h.max(1e-4)).clamp(0.005, 1.0));
            }
        }
        self.dirty = true;
        let ed = w.global::<Ed>();
        ed.set_guide_x(guides.guide_x.unwrap_or(-1.0));
        ed.set_guide_y(guides.guide_y.unwrap_or(-1.0));
        self.redraw_dragging(w);
        self.push_sel(w);
    }

    pub fn release(&mut self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        if let Drag::Band(..) = self.drag
            && ed.get_band_on()
        {
            let b = ed.get_band();
            let n = self.pkg().map_or(0, |p| p.theme.layers.len());
            // Everything that lies entirely inside the frame.
            let inside: Vec<usize> = (0..n)
                .filter(|&i| {
                    self.shown_rect(i).is_some_and(|r| {
                        r.x >= b.x && r.y >= b.y && r.x + r.w <= b.x + b.w && r.y + r.h <= b.y + b.h
                    })
                })
                .collect();
            let mut all = self.selection();
            all.retain(|i| !inside.contains(i) && self.sel != Some(*i));
            all.extend(inside);
            self.set_selection(all);
            self.reselected(w);
        }
        ed.set_band_on(false);
        ed.set_guide_x(-1.0);
        ed.set_guide_y(-1.0);
        let moved = self.drag_recorded;
        self.drag = Drag::None;
        self.drag_base.clear();
        self.drag_recorded = false;
        self.hist.seal();
        if moved {
            self.push_fields(w);
            self.push_layers(w);
            self.push_sel(w);
            self.push_header(w);
        }
    }

    /// Frame around the layer under the mouse pointer.
    pub fn hover(&mut self, fx: f32, fy: f32, w: &AppWindow) {
        let ed = w.global::<Ed>();
        let hit = self
            .layer_at(fx, fy)
            .filter(|i| !self.selection().contains(i))
            .and_then(|i| self.shown_rect(i))
            .filter(|r| r.w < 0.99 || r.h < 0.99);
        ed.set_hover_on(hit.is_some());
        if let Some(r) = hit {
            ed.set_hover(Self::boxed(r));
        }
    }

    pub fn nudge(&mut self, dx: i32, dy: i32, w: &AppWindow) {
        let all = self.selection();
        if all.is_empty() {
            return;
        }
        let Some(p) = self.pkg() else { return };
        let before = p.theme.clone();
        self.history(before.clone(), self.sel, Some("nudge"));
        let Some(p) = self.pkg_mut() else { return };
        let (cw, ch) = (p.theme.canvas.width as f32, p.theme.canvas.height as f32);
        for i in all {
            if let Some(l) = p.theme.layers.get_mut(i) {
                let r = edit::rect_mut(l);
                r.x = ((r.x * cw).round() + dx as f32) / cw;
                r.y = ((r.y * ch).round() + dy as f32) / ch;
            }
        }
        self.changed(w);
        self.push_fields(w);
    }

    pub fn field(&mut self, key: &str, value: &str, refresh: bool, w: &AppWindow) {
        if key == "display" && self.sel.is_none() {
            self.made_for(value, w);
            return;
        }
        let sel = self.sel;
        let all = self.selection();
        let Some(p) = self.pkg_mut() else { return };
        let mut theme = p.theme.clone();
        match edit::set_field(&mut theme, sel, key, value) {
            Ok(()) => {
                // Multi-selection: the same setting for all of them that support it.
                if key != "fx_name" {
                    for i in all.into_iter().filter(|&i| Some(i) != sel) {
                        let _ = edit::set_field(&mut theme, Some(i), key, value);
                    }
                }
                let before = std::mem::replace(&mut p.theme, theme);
                self.history(before, sel, Some(key));
                self.error.clear();
                let canvas_changed = matches!(key, "width" | "height");
                if canvas_changed {
                    self.push_header(w);
                }
                if matches!(key, "font" | "sensor" | "src") {
                    // New sensor: read the value immediately so the preview is correct.
                    self.read_sensors();
                }
                self.changed(w);
                if refresh || matches!(key, "fx_anim" | "fx_show_if") {
                    self.push_fields(w);
                }
            }
            Err(e) => {
                let k = t(&format!("ed.f.{key}"));
                let msg = match e {
                    FieldError::Number => "ed.err.number",
                    FieldError::Color => "ed.err.color",
                    FieldError::Range => "ed.err.range",
                    FieldError::Choice | FieldError::Unknown => "ed.err.choice",
                };
                self.error = tf(msg, &[("key", &k)]);
                self.push_header(w);
            }
        }
    }

    // ------------------------------------------------------------ Color picker, dragging numbers

    /// Open the color picker for a field.
    pub fn color_open(&mut self, key: &str, value: &str, w: &AppWindow) {
        let [r, g, b, a] = parse_color(value).unwrap_or([255, 255, 255, 255]);
        let (h, s, v) = rgb_to_hsv(r, g, b);
        let ed = w.global::<Ed>();
        ed.set_cp_key(key.into());
        ed.set_cp_h(h);
        ed.set_cp_s(s);
        ed.set_cp_v(v);
        ed.set_cp_a(f32::from(a) / 255.0);
        ed.set_cp_hex(value.into());
        ed.set_cp_used(ModelRc::new(VecModel::from(self.used_colors())));
        ed.set_cp_open(true);
    }

    /// Colors the theme already uses (at most 16).
    fn used_colors(&self) -> Vec<EdSwatch> {
        let Some(p) = self.pkg() else {
            return Vec::new();
        };
        let mut seen: Vec<String> = Vec::new();
        for l in &p.theme.layers {
            let fields = edit::layer_fields(l, &p.theme.canvas, &[])
                .into_iter()
                .chain(edit::fx_fields(l, &p.theme.properties, &p.theme.canvas));
            for f in fields.filter(|f| f.kind == FieldKind::Color) {
                let c = f.value.to_lowercase();
                if !c.is_empty() && !seen.contains(&c) {
                    seen.push(c);
                }
            }
        }
        seen.into_iter()
            .take(16)
            .filter_map(|s| {
                let [r, g, b, a] = parse_color(&s)?;
                Some(EdSwatch {
                    c: slint::Color::from_argb_u8(a, r, g, b),
                    s: s.into(),
                })
            })
            .collect()
    }

    /// New color from the color picker (slider or field dragged).
    pub fn color_move(&mut self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        let [r, g, b] = hsv_to_rgb(ed.get_cp_h(), ed.get_cp_s(), ed.get_cp_v());
        let a = (ed.get_cp_a() * 255.0).round() as u8;
        let hex = if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        };
        ed.set_cp_hex(hex.as_str().into());
        let key = ed.get_cp_key();
        self.field(&key, &hex, false, w);
        self.refresh_rows(w);
    }

    /// Update the values in the existing property rows without rebuilding them (otherwise the row
    /// under the mouse would lose its handle).
    fn refresh_rows(&mut self, w: &AppWindow) {
        let Some(p) = self.pkg() else { return };
        let theme = p.theme.clone();
        let ed = w.global::<Ed>();
        let Some(l) = self.sel.and_then(|i| theme.layers.get(i)) else {
            return;
        };
        let sensors = self.sensor_ids();
        let main = edit::layer_fields(l, &theme.canvas, &sensors);
        let fx = edit::fx_fields(l, &theme.properties, &theme.canvas);
        for (model, fields) in [(ed.get_fields(), main), (ed.get_fx_fields(), fx)] {
            for f in fields {
                let row = (0..model.row_count())
                    .find(|&i| model.row_data(i).is_some_and(|r| r.key == f.key));
                if let Some(i) = row {
                    model.set_row_data(i, self.ui_field(f));
                }
            }
        }
    }

    pub fn scrub_start(&mut self, key: &str, value: &str) {
        self.hist.seal();
        let value = value.trim().replace(',', ".").parse().ok();
        self.scrub = value.map(|v| (key.to_string(), v));
    }

    /// `steps`: horizontal distance since grabbing.
    pub fn scrub_to(&mut self, steps: f32, w: &AppWindow) {
        let Some((key, base)) = self.scrub.clone() else {
            return;
        };
        let step = if key == "fx_period" { 0.1 } else { 1.0 };
        let v = base + f64::from(steps.round()) * step;
        let v = (v * 10.0).round() / 10.0;
        self.field(&key, &v.to_string(), false, w);
        // Simply stop at the limit, without an error message.
        if !self.error.is_empty() {
            self.error.clear();
            self.push_header(w);
        }
        self.refresh_rows(w);
    }

    fn record(&mut self) {
        if let Some(p) = self.pkg() {
            let before = p.theme.clone();
            self.history(before, self.sel, None);
        }
    }

    pub fn add(&mut self, kind: &str, w: &AppWindow) {
        let Some(p) = self.pkg() else { return };
        if p.theme.layers.len() >= de_theme::package::MAX_LAYERS {
            self.error = t("ed.err.full");
            self.push_header(w);
            return;
        }
        let layers = match kind {
            "music" => edit::music_player(&p.theme.canvas),
            "mic" => edit::mic_indicator(&p.theme.canvas),
            "split_clock" => edit::split_clock(&p.theme.canvas, false),
            "stacked_clock" => edit::split_clock(&p.theme.canvas, true),
            "date_block" => edit::date_block(&p.theme.canvas),
            _ => edit::new_layer(kind, &p.theme.canvas)
                .into_iter()
                .map(Into::into)
                .collect(),
        };
        if layers.is_empty() || p.theme.layers.len() + layers.len() > de_theme::package::MAX_LAYERS
        {
            return;
        }
        self.record();
        let count = layers.len();
        let Some(p) = self.pkg_mut() else { return };
        p.theme.layers.extend(layers);
        let n = p.theme.layers.len();
        self.read_sensors();
        // All parts of a block stay selected, so it can be moved right away.
        self.set_selection((n - count..n).collect());
        self.changed(w);
        self.reselected(w);
    }

    pub fn add_image(&mut self, name: &str, bytes: Vec<u8>, w: &AppWindow) {
        if image::guess_format(&bytes).is_err() {
            self.error = t("ed.err.image");
            self.push_header(w);
            return;
        }
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        match edit::add_image(p, name, bytes) {
            Ok(i) => {
                self.changed(w);
                self.select(i as i32, w);
            }
            Err(e) => {
                self.error = if e == "layers" {
                    t("ed.err.full")
                } else {
                    t("ed.err.image")
                };
                self.push_header(w);
            }
        }
    }

    /// New 3D object from an OBJ or STL file.
    pub fn add_model(&mut self, name: &str, bytes: Vec<u8>, w: &AppWindow) {
        if let Err(e) = de_theme::mesh::load(name, &bytes) {
            self.error = model_error(&e);
            self.push_header(w);
            return;
        }
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        match edit::add_model(p, name, bytes) {
            Ok(i) => {
                self.changed(w);
                self.select(i as i32, w);
            }
            Err(e) => {
                self.error = if e == "layers" {
                    t("ed.err.full")
                } else {
                    model_error(&e)
                };
                self.push_header(w);
            }
        }
    }

    /// New image or font file for the `key` field of the chosen layer. Type of the chosen layer
    /// (`image`, `video`, …).
    pub fn selected_kind(&self) -> Option<&'static str> {
        let p = self.pkg()?;
        Some(edit::kind_of(p.theme.layers.get(self.sel?)?))
    }

    pub fn add_video(&mut self, name: &str, bytes: Vec<u8>, w: &AppWindow) {
        if bytes.is_empty() {
            self.error = t("ed.err.video");
            self.push_header(w);
            return;
        }
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        match edit::add_video(p, name, bytes, None) {
            Ok(i) => {
                self.changed(w);
                self.select(i as i32, w);
            }
            Err(_) => {
                self.error = t("ed.err.video");
                self.push_header(w);
            }
        }
    }

    pub fn set_file_field(&mut self, key: &str, name: &str, bytes: Vec<u8>, w: &AppWindow) {
        if key == "audio" {
            if bytes.is_empty() || !de_theme::package::is_audio_name(name) {
                self.error = t("ed.err.audio");
                self.push_header(w);
                return;
            }
            let Some(p) = self.pkg_mut() else { return };
            match edit::import_asset(p, name, bytes) {
                Ok(asset) => self.field("audio", &asset, true, w),
                Err(_) => {
                    self.error = t("ed.err.audio");
                    self.push_header(w);
                }
            }
            return;
        }
        if key == "src" && self.selected_kind() == Some("model") {
            if let Err(e) = de_theme::mesh::load(name, &bytes) {
                self.error = model_error(&e);
                self.push_header(w);
                return;
            }
            let Some(p) = self.pkg_mut() else { return };
            match edit::import_asset(p, name, bytes) {
                Ok(asset) => self.field("src", &asset, true, w),
                Err(e) => {
                    self.error = model_error(&e);
                    self.push_header(w);
                }
            }
            return;
        }
        let video = self.selected_kind() == Some("video");
        if video && (bytes.is_empty() || !de_theme::package::is_video_name(name)) {
            self.error = t("ed.err.video");
            self.push_header(w);
            return;
        }
        if key == "src" && !video && image::guess_format(&bytes).is_err() {
            self.error = t("ed.err.image");
            self.push_header(w);
            return;
        }
        let Some(p) = self.pkg_mut() else { return };
        match edit::import_asset(p, name, bytes) {
            Ok(asset) => self.field(key, &asset, true, w),
            Err(_) => {
                self.error = t("ed.err.image");
                self.push_header(w);
            }
        }
    }

    /// Command from the ribbon, context menu, or keyboard.
    pub fn command(&mut self, cmd: &str, w: &AppWindow) {
        if self.pkg().is_none() {
            return;
        }
        let all = self.selection();
        let n = self.pkg().map_or(0, |p| p.theme.layers.len());
        match cmd {
            "select-all" => {
                self.set_selection((0..n).collect());
                return self.reselected(w);
            }
            "deselect" => return self.select(-1, w),
            "copy" | "cut" => {
                if all.is_empty() {
                    return;
                }
                let clip = self.pkg().map(|p| arrange::copy(&p.theme, &all));
                self.clip = clip.unwrap_or_default();
                if cmd == "copy" {
                    return self.push_sel(w);
                }
            }
            "paste" => {
                if self.clip.is_empty() {
                    return;
                }
            }
            _ => {
                if all.is_empty() {
                    return;
                }
            }
        }
        self.record();
        let clip = self.clip.clone();
        let top = all.last().copied();
        let Some(p) = self.pkg_mut() else { return };
        let theme = &mut p.theme;
        let picked = match cmd {
            "cut" | "delete" => {
                arrange::remove(theme, &all);
                Vec::new()
            }
            "paste" => arrange::paste(theme, &clip, top, 16.0),
            "duplicate" => {
                let copies = arrange::copy(theme, &all);
                arrange::paste(theme, &copies, top, 16.0)
            }
            "up" | "down" => {
                let up = cmd == "up";
                // From the edge; otherwise selected neighbors swap places.
                let mut order = all.clone();
                if up {
                    order.reverse();
                }
                let mut out: Vec<usize> = Vec::new();
                for i in order {
                    let blocked = if up { i + 1 } else { i.wrapping_sub(1) };
                    let j = if out.contains(&blocked) {
                        i
                    } else {
                        edit::reorder(theme, i, up)
                    };
                    out.push(j);
                }
                out
            }
            "front" | "back" => {
                let layers = arrange::copy(theme, &all);
                arrange::remove(theme, &all);
                let at = if cmd == "front" {
                    theme.layers.len()
                } else {
                    0
                };
                let count = layers.len();
                for (k, l) in layers.into_iter().enumerate() {
                    theme.layers.insert(at + k, l);
                }
                (at..at + count).collect()
            }
            "hide" => {
                let hide = all.iter().any(|&i| !theme.layers[i].fx.hidden);
                for &i in &all {
                    theme.layers[i].fx.hidden = hide;
                }
                all.clone()
            }
            "dist-h" | "dist-v" => {
                arrange::distribute(theme, &all, cmd == "dist-h");
                all.clone()
            }
            "fill" => {
                for &i in &all {
                    *edit::rect_mut(&mut theme.layers[i]) = Rect {
                        x: 0.0,
                        y: 0.0,
                        w: 1.0,
                        h: 1.0,
                    };
                }
                all.clone()
            }
            _ => {
                let Some(mode) = cmd.strip_prefix("align-") else {
                    return;
                };
                arrange::align(theme, &all, mode);
                all.clone()
            }
        };
        let full = matches!(cmd, "paste" | "duplicate") && picked.is_empty();
        let mut picked = picked;
        picked.sort_unstable();
        self.set_selection(picked);
        self.error.clear();
        if full {
            self.error = t("ed.err.full");
        }
        self.changed(w);
        self.push_fields(w);
    }

    /// Drag a layer in the explorer to another position.
    pub fn move_layer(&mut self, from: i32, to: i32, w: &AppWindow) {
        let n = self.pkg().map_or(0, |p| p.theme.layers.len()) as i32;
        let to = to.clamp(0, (n - 1).max(0));
        if from < 0 || from >= n || from == to {
            return;
        }
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        let at = arrange::move_to(&mut p.theme, from as usize, to as usize);
        self.sel = at;
        self.more.clear();
        self.changed(w);
        self.push_fields(w);
    }

    /// Eye button in the explorer.
    pub fn toggle_hidden(&mut self, idx: i32, w: &AppWindow) {
        let Ok(i) = usize::try_from(idx) else { return };
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        let Some(l) = p.theme.layers.get_mut(i) else {
            return;
        };
        l.fx.hidden = !l.fx.hidden;
        self.changed(w);
        self.push_fields(w);
    }

    pub fn rename(&mut self, idx: i32, name: &str, w: &AppWindow) {
        let Ok(i) = usize::try_from(idx) else { return };
        self.record();
        let Some(p) = self.pkg_mut() else { return };
        let Some(l) = p.theme.layers.get_mut(i) else {
            return;
        };
        l.fx.name = name.trim().chars().take(64).collect();
        self.changed(w);
        self.push_fields(w);
    }

    pub fn undo(&mut self, redo: bool, w: &AppWindow) {
        let Some(r) = self.renderer.as_mut() else {
            return;
        };
        let theme = &mut r.package_mut().theme;
        let ok = if redo {
            self.hist.redo(theme)
        } else {
            self.hist.undo(theme)
        };
        if !ok {
            return;
        }
        let n = theme.layers.len();
        self.sel = self.sel.filter(|&i| i < n);
        self.more.retain(|&i| i < n);
        self.error.clear();
        self.changed(w);
        self.push_fields(w);
    }

    // ------------------------------------------------------------ Selection lists

    pub fn pick(&mut self, key: &str, w: &AppWindow) -> bool {
        let ed = w.global::<Ed>();
        let current = self
            .sel
            .and_then(|i| {
                let p = self.pkg()?;
                let sensors: Vec<String> = Vec::new();
                let l = p.theme.layers.get(i)?;
                edit::layer_fields(l, &p.theme.canvas, &sensors)
                    .into_iter()
                    .chain(edit::fx_fields(l, &p.theme.properties, &p.theme.canvas))
                    .find(|f| f.key == key)
                    .map(|f| f.value)
            })
            .unwrap_or_default();
        match key {
            "sensor" | "fx_rotate_from" => {
                self.picker = if key == "sensor" {
                    Picker::Sensor
                } else {
                    Picker::Needle
                };
                // Read all values once so the list shows what the PC is currently measuring.
                let ids = self.sensor_ids();
                if let Some(hub) = self.hub.as_mut() {
                    let all = hub.read(&ids);
                    for (k, v) in all {
                        self.values.entry(k).or_insert(v);
                    }
                }
                ed.set_picker_title(t("ed.pick_sensor").into());
            }
            "src" => {
                self.picker = Picker::Image;
                ed.set_picker_title(t("ed.pick_image").into());
            }
            "font" => {
                self.picker = Picker::Font;
                if self.fonts.is_none() {
                    self.fonts = Some(de_theme::font::families());
                }
                ed.set_picker_title(t("ed.pick_font").into());
            }
            _ => return false,
        }
        ed.set_picker_current(current.into());
        ed.set_picker_search("".into());
        self.picker_group.clear();
        ed.set_picker_group("".into());
        ed.set_picker_groups(ModelRc::default());
        self.picker_filter("", w);
        ed.set_picker_open(true);
        true
    }

    pub fn picker_filter(&mut self, text: &str, w: &AppWindow) {
        let q = text.trim().to_lowercase();
        let hit = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
        let items: Vec<PickItem> = match self.picker {
            Picker::Sensor | Picker::Needle => {
                let values = self.values.clone();
                let de = german();
                let group = self.picker_group.clone();
                let found: Vec<(String, String)> = self
                    .all_sensors_list()
                    .iter()
                    .filter(|(id, l)| hit(id) || hit(l))
                    .cloned()
                    .collect();
                // Ranges with count (for the bar on the left)
                let groups: Vec<PickItem> = SENSOR_GROUPS
                    .iter()
                    .filter_map(|g| {
                        let n = found
                            .iter()
                            .filter(|(id, _)| sensor_group(id) == *g)
                            .count();
                        (n > 0).then(|| PickItem {
                            value: (*g).into(),
                            label: t(&format!("ed.sg.{g}")).into(),
                            sub: n.to_string().into(),
                            header: false,
                        })
                    })
                    .collect();
                w.global::<Ed>()
                    .set_picker_groups(ModelRc::new(VecModel::from(groups)));
                let mut v = Vec::new();
                // Pointer: also "none" and the clock hands.
                if self.picker == Picker::Needle && group.is_empty() {
                    let fixed = std::iter::once((edit::NO_LINK, t("ed.link.none"))).chain(
                        de_theme::model::CLOCK_NEEDLES
                            .iter()
                            .map(|n| (*n, needle_label(n))),
                    );
                    v.extend(fixed.filter(|(_, l)| hit(l)).map(|(id, l)| PickItem {
                        value: id.into(),
                        label: l.into(),
                        sub: "".into(),
                        header: false,
                    }));
                }
                for g in SENSOR_GROUPS {
                    if !group.is_empty() && group != g {
                        continue;
                    }
                    let mut rows: Vec<&(String, String)> = found
                        .iter()
                        .filter(|(id, _)| sensor_group(id) == g)
                        .collect();
                    if rows.is_empty() {
                        continue;
                    }
                    rows.sort_by_key(|(id, _)| sensor_order(id));
                    v.push(PickItem {
                        value: "".into(),
                        label: t(&format!("ed.sg.{g}")).into(),
                        sub: "".into(),
                        header: true,
                    });
                    v.extend(rows.into_iter().map(|(id, l)| {
                        PickItem {
                            value: id.clone().into(),
                            label: l.clone().into(),
                            sub: values
                                .get(id)
                                .zip(de_sensors::unit_of(id))
                                .map(|(v, u)| de_sensors::format(*v, u, de))
                                .unwrap_or_else(|| t("ed.no_value"))
                                .into(),
                            header: false,
                        }
                    }));
                }
                v
            }
            Picker::Font => {
                let mut v: Vec<PickItem> = self
                    .pkg()
                    .map(|p| {
                        p.assets
                            .keys()
                            .filter(|k| {
                                let l = k.to_lowercase();
                                l.ends_with(".ttf") || l.ends_with(".otf")
                            })
                            .filter(|k| hit(k))
                            .map(|k| PickItem {
                                header: false,
                                value: k.clone().into(),
                                label: k.trim_start_matches("assets/").into(),
                                sub: t("ed.font_file").into(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                v.push(PickItem {
                    header: false,
                    value: "__file__".into(),
                    label: format!("{} …", t("dialog.pick_font")).into(),
                    sub: "TTF / OTF".into(),
                });
                v.extend(
                    self.fonts
                        .iter()
                        .flatten()
                        .filter(|f| hit(f))
                        .map(|f| PickItem {
                            header: false,
                            value: f.clone().into(),
                            label: f.clone().into(),
                            sub: "".into(),
                        }),
                );
                v
            }
            Picker::Image => {
                let mut v: Vec<PickItem> = self
                    .pkg()
                    .map(|p| {
                        p.assets
                            .iter()
                            .filter(|(k, _)| asset_kind(k) == "image")
                            .filter(|(k, _)| hit(k))
                            .map(|(k, b)| {
                                let dims = image::ImageReader::new(std::io::Cursor::new(b))
                                    .with_guessed_format()
                                    .ok()
                                    .and_then(|r| r.into_dimensions().ok());
                                PickItem {
                                    header: false,
                                    value: k.clone().into(),
                                    label: k.trim_start_matches("assets/").into(),
                                    sub: dims
                                        .map(|(a, b)| format!("{a} × {b} px"))
                                        .unwrap_or_default()
                                        .into(),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                v.insert(
                    0,
                    PickItem {
                        header: false,
                        value: "__file__".into(),
                        label: format!("{} …", t("dialog.pick_image")).into(),
                        sub: "PNG / JPG".into(),
                    },
                );
                v
            }
            Picker::None => Vec::new(),
        };
        w.global::<Ed>()
            .set_picker_items(ModelRc::new(VecModel::from(items)));
    }

    /// Choose a range in the sensor selection (empty: all).
    pub fn picker_set_group(&mut self, group: &str, w: &AppWindow) {
        self.picker_group = group.to_string();
        w.global::<Ed>().set_picker_group(group.into());
        let q = w.global::<Ed>().get_picker_search().to_string();
        self.picker_filter(&q, w);
    }

    /// Is the open selection list the one for images?
    pub fn picking_image(&self) -> bool {
        self.picker == Picker::Image
    }

    /// Take the value from the selection list. `false` if a file should be chosen.
    pub fn picker_choose(&mut self, value: &str, w: &AppWindow) -> bool {
        if value == "__file__" {
            return false;
        }
        let key = match self.picker {
            Picker::Sensor => "sensor",
            Picker::Needle => "fx_rotate_from",
            Picker::Font => "font",
            Picker::Image => "src",
            Picker::None => return true,
        };
        self.picker = Picker::None;
        self.field(key, value, true, w);
        true
    }
}

// ------------------------------------------------------------------ Dialogs & callbacks

#[cfg(test)]
pub(crate) mod probe {
    use super::Editor;
    use crate::AppWindow;
    use std::cell::RefCell;

    thread_local! {
        static ED: RefCell<Option<(Editor, AppWindow)>> = const { RefCell::new(None) };
    }

    pub fn start(e: Editor, w: AppWindow) {
        ED.with(|c| *c.borrow_mut() = Some((e, w)));
    }

    pub fn stop() {
        ED.with(|c| c.borrow_mut().take());
    }

    pub fn active() -> bool {
        ED.with(|c| c.try_borrow().map_or(true, |b| b.is_some()))
    }

    pub fn with<R>(f: impl FnOnce(&mut Editor, &AppWindow) -> R) -> Option<R> {
        ED.with(|c| {
            let mut b = c.try_borrow_mut().ok()?;
            let (e, w) = b.as_mut()?;
            Some(f(e, w))
        })
    }
}

/// RGB (0–255) → hue, saturation, brightness (each 0–1).
fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let x = |n: f32| {
        let k = (n + h).rem_euclid(6.0);
        let c = v - v * s * k.min(4.0 - k).clamp(0.0, 1.0);
        (c * 255.0).round() as u8
    };
    [x(5.0), x(3.0), x(1.0)]
}

/// Name of a clock hand (`clock.minute` → `Clock: minute`).
fn needle_label(id: &str) -> String {
    t(&format!("ed.needle.{}", id.trim_start_matches("clock.")))
}

fn with_ed<R>(f: impl FnOnce(&mut Editor, &AppWindow) -> R) -> Option<R> {
    // Control demos run without the whole app: the editor stands here.
    #[cfg(test)]
    if probe::active() {
        return probe::with(f);
    }
    crate::app::with_app(|a| {
        let w = a.window.as_ref()?.clone_strong();
        Some(f(&mut a.editor, &w))
    })
    .flatten()
}

/// Save dialog. Returns the chosen path (always with `.detheme`).
fn ask_save_path(name: &str, current: Option<&Path>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new()
        .set_title(t("dialog.save_theme"))
        .add_filter(t("dialog.themes"), &de_core::library::THEME_EXTENSIONS)
        .set_file_name(format!("{}.detheme", file_stem_for(name)));
    let dir = current
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .or_else(themes_dir);
    if let Some(dir) = dir {
        let _ = std::fs::create_dir_all(&dir);
        d = d.set_directory(dir);
    }
    let p = d.save_file()?;
    Some(
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("detheme"))
        {
            p
        } else {
            p.with_extension("detheme")
        },
    )
}

/// Saves; without a file (or with `force_dialog`) a dialog asks for the location.
/// `true` if it was saved.
fn save(force_dialog: bool) -> bool {
    let Some((name, path)) =
        crate::app::with_app(|a| (a.editor.name(), a.editor.path().map(Path::to_path_buf)))
    else {
        return false;
    };
    let target = match path {
        Some(p) if !force_dialog => p,
        other => match ask_save_path(&name, other.as_deref()) {
            Some(p) => p,
            None => return false,
        },
    };
    crate::app::with_app(|a| {
        let w = a.window.as_ref().map(|w| w.clone_strong());
        match a.editor.save_to(&target, w.as_ref()) {
            Ok(()) => {
                a.editor_saved(&target);
                true
            }
            Err(e) => {
                let msg = tf("ed.err.save", &[("err", &e)]);
                if let Some(w) = &w {
                    crate::ask::notify(w, "Display Engine", &msg);
                }
                false
            }
        }
    })
    .unwrap_or(false)
}

/// Before New/Open/Quit: ask about unsaved changes and only then continue. "Cancel" does nothing.
pub fn confirm_discard(then: impl FnOnce() + 'static) {
    let dirty = crate::app::with_app(|a| a.editor.dirty().then(|| a.editor.name())).flatten();
    let Some(name) = dirty else {
        return then();
    };
    let w = crate::app::with_app(|a| {
        a.open_window();
        a.window.as_ref().map(|w| w.clone_strong())
    })
    .flatten();
    let Some(w) = w else { return };
    let buttons = [t("ed.ask_save"), t("ed.ask_discard"), t("ed.ask_cancel")];
    crate::ask::ask(
        &w,
        &t("ed.ask_save_title"),
        &tf("ed.ask_save_text", &[("name", &name)]),
        &buttons,
        false,
        |i| match i {
            0 if save(false) => then(),
            1 => {
                // As in Word: "Don't save" really discards the changes.
                crate::app::with_app(|a| {
                    a.editor.discard();
                    if let Some(w) = a.window.as_ref() {
                        a.editor.push_all(w);
                    }
                });
                then();
            }
            _ => {}
        },
    );
}

fn pick_file(title: &str, filter: &str, ext: &[&str]) -> Option<(String, Vec<u8>)> {
    let p = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(filter, ext)
        .pick_file()?;
    let name = p.file_name()?.to_string_lossy().to_string();
    let len = std::fs::metadata(&p).ok()?.len();
    if len > de_theme::package::MAX_FILE_BYTES {
        return Some((name, Vec::new()));
    }
    Some((name, std::fs::read(&p).ok()?))
}

fn pick_video() -> Option<(String, Vec<u8>)> {
    pick_file(
        &t("dialog.pick_video"),
        &t("dialog.videos"),
        &de_theme::package::VIDEO_EXTENSIONS,
    )
}

fn pick_image() -> Option<(String, Vec<u8>)> {
    pick_file(
        &t("dialog.pick_image"),
        &t("dialog.images"),
        &["png", "jpg", "jpeg"],
    )
}

fn pick_model() -> Option<(String, Vec<u8>)> {
    pick_file(
        &t("dialog.pick_model"),
        &t("dialog.models"),
        &de_theme::mesh::EXTENSIONS,
    )
}

/// Message about a 3D file that cannot be applied.
fn model_error(e: &str) -> String {
    if e == "size" || e.contains("Dreiecke") {
        t("ed.err.model_big")
    } else {
        t("ed.err.model")
    }
}

fn pick_font() -> Option<(String, Vec<u8>)> {
    pick_file(&t("dialog.pick_font"), &t("dialog.fonts"), &["ttf", "otf"])
}

pub fn wire(w: &AppWindow) {
    let ed = w.global::<Ed>();
    ed.on_new_theme(|| {
        confirm_discard(|| {
            crate::app::with_app(|a| {
                let (cw, ch) = a.editor_canvas_size();
                let id = a.editor_display_id();
                let w = a.window.as_ref().map(|w| w.clone_strong());
                a.editor.new_blank(cw, ch, &id, w.as_ref());
            });
        });
    });
    ed.on_template(|| {
        confirm_discard(|| {
            with_ed(|e, w| e.template(Some(w)));
        });
    });
    ed.on_open(|| {
        confirm_discard(|| {
            let Some(p) = rfd::FileDialog::new()
                .set_title(t("dialog.open_theme"))
                .add_filter(t("dialog.themes"), &["detheme", "json"])
                .set_directory(themes_dir().filter(|d| d.exists()).unwrap_or_default())
                .pick_file()
            else {
                return;
            };
            if let Some(Err(e)) = with_ed(|e, w| e.open(&p, Some(w))) {
                let msg = tf("ed.err.open", &[("err", &e)]);
                with_ed(|_, w| crate::ask::notify(w, "Display Engine", &msg));
            }
        });
    });
    ed.on_save(|| {
        save(false);
    });
    ed.on_save_as(|| {
        save(true);
    });
    ed.on_show(|| {
        crate::app::with_app(|a| a.editor_show());
    });
    ed.on_undo(|| {
        with_ed(|e, w| e.undo(false, w));
    });
    ed.on_redo(|| {
        with_ed(|e, w| e.undo(true, w));
    });
    ed.on_add(|kind| {
        if kind == "video" {
            if let Some((name, bytes)) = pick_video() {
                with_ed(|e, w| e.add_video(&name, bytes, w));
            }
        } else if kind == "model_file" {
            if let Some((name, bytes)) = pick_model() {
                with_ed(|e, w| e.add_model(&name, bytes, w));
            }
        } else if kind == "image" {
            if let Some((name, bytes)) = pick_image() {
                with_ed(|e, w| e.add_image(&name, bytes, w));
            }
        } else {
            with_ed(|e, w| e.add(&kind, w));
        }
    });
    ed.on_select(|i| {
        with_ed(|e, w| e.select(i, w));
    });
    ed.on_color_open(|key, value| {
        with_ed(|e, w| e.color_open(&key, &value, w));
    });
    ed.on_color_move(|| {
        with_ed(|e, w| e.color_move(w));
    });
    ed.on_scrub_start(|key, value| {
        with_ed(|e, _| e.scrub_start(&key, &value));
    });
    ed.on_scrub(|steps| {
        with_ed(|e, w| e.posed(w, |e, w| e.scrub_to(steps, w)));
    });
    ed.on_tl_toggle(|| {
        with_ed(|e, w| e.tl_toggle(w));
    });
    ed.on_tl_play(|| {
        with_ed(|e, w| e.tl_play(w));
    });
    ed.on_tl_record_toggle(|| {
        with_ed(|e, w| e.tl_record(w));
    });
    ed.on_tl_seek(|t| {
        with_ed(|e, w| e.tl_seek(t, w));
    });
    ed.on_tl_add_key(|| {
        with_ed(|e, w| e.tl_add_key(w));
    });
    ed.on_tl_delete_key(|| {
        with_ed(|e, w| e.tl_delete_key(w));
    });
    ed.on_tl_next_ease(|| {
        with_ed(|e, w| e.tl_ease(w));
    });
    ed.on_tl_move_key(|layer, from, to| {
        with_ed(|e, w| e.tl_move_key(layer, from, to, w));
    });
    ed.on_tl_set_duration(|v| {
        with_ed(|e, w| e.tl_duration(&v, w));
    });
    ed.on_select_more(|i| {
        with_ed(|e, w| e.toggle(i, w));
    });
    ed.on_press(|x, y, add| {
        with_ed(|e, w| e.posed(w, |e, w| e.press(x, y, add, w)));
    });
    ed.on_drag(|dx, dy, free, shift, view| {
        with_ed(|e, w| {
            let snap = w.global::<Ed>().get_snap() && !free;
            e.posed(w, |e, w| e.drag_to(dx, dy, snap, shift, view, w))
        });
    });
    ed.on_resize_start(|hx, hy| {
        with_ed(|e, w| e.posed(w, |e, _| e.resize_start(hx, hy)));
    });
    ed.on_rotate_start(|x, y| {
        with_ed(|e, w| e.posed(w, |e, _| e.rotate_start(x, y)));
    });
    ed.on_rotate(|x, y, free| {
        with_ed(|e, w| e.posed(w, |e, w| e.rotate_to(x, y, free, w)));
    });
    ed.on_release(|| {
        with_ed(|e, w| e.posed(w, |e, w| e.release(w)));
    });
    ed.on_hover_at(|x, y| {
        with_ed(|e, w| e.hover(x, y, w));
    });
    ed.on_nudge(|dx, dy| {
        with_ed(|e, w| e.posed(w, |e, w| e.nudge(dx, dy, w)));
    });
    ed.on_command(|cmd| {
        with_ed(|e, w| {
            // Aligning only changes the position; the rest rebuilds the layer list.
            if cmd == "fill" || cmd.starts_with("align-") || cmd.starts_with("dist-") {
                e.posed(w, |e, w| e.command(&cmd, w));
            } else {
                e.command(&cmd, w);
            }
        });
    });
    ed.on_move_layer(|from, to| {
        with_ed(|e, w| e.move_layer(from, to, w));
    });
    ed.on_toggle_hidden(|i| {
        with_ed(|e, w| e.toggle_hidden(i, w));
    });
    ed.on_rename(|i, name| {
        with_ed(|e, w| e.rename(i, &name, w));
    });
    ed.on_field(|key, value, refresh| {
        with_ed(|e, w| e.posed(w, |e, w| e.field(&key, &value, refresh, w)));
    });
    ed.on_add_prop(|kind| {
        with_ed(|e, w| e.add_prop(&kind, w));
    });
    ed.on_remove_prop(|i| {
        with_ed(|e, w| e.remove_prop(i.max(0) as usize, w));
    });
    ed.on_set_prop(|i, key, value, refresh| {
        with_ed(|e, w| e.set_prop(i.max(0) as usize, &key, &value, refresh, w));
    });
    ed.on_pick(|key| {
        if key == "audio" {
            if let Some((name, bytes)) = pick_file(
                &t("dialog.pick_audio"),
                &t("dialog.audio"),
                &de_theme::package::AUDIO_EXTENSIONS,
            ) {
                with_ed(|e, w| e.set_file_field("audio", &name, bytes, w));
            }
            return;
        }
        if key == "src" && with_ed(|e, _| e.selected_kind() == Some("model")).unwrap_or(false) {
            if let Some((name, bytes)) = pick_model() {
                with_ed(|e, w| e.set_file_field("src", &name, bytes, w));
            }
            return;
        }
        if key == "src" {
            let video = with_ed(|e, _| e.selected_kind() == Some("video")).unwrap_or(false);
            if video {
                if let Some((name, bytes)) = pick_video() {
                    with_ed(|e, w| e.set_file_field("src", &name, bytes, w));
                }
                return;
            }
            // Images: first offer the images in the theme, then a new file.
        }
        with_ed(|e, w| e.pick(&key, w));
    });
    ed.on_picker_filter(|text| {
        with_ed(|e, w| e.picker_filter(&text, w));
    });
    ed.on_picker_choose(|value| {
        let image = with_ed(|e, _| e.picking_image()).unwrap_or(false);
        let done = with_ed(|e, w| e.picker_choose(&value, w)).unwrap_or(true);
        if done {
            return;
        }
        if image {
            if let Some((name, bytes)) = pick_image() {
                with_ed(|e, w| e.set_file_field("src", &name, bytes, w));
            }
        } else if let Some((name, bytes)) = pick_font() {
            with_ed(|e, w| e.set_file_field("font", &name, bytes, w));
        }
    });
    ed.on_picker_set_group(|g| {
        with_ed(|e, w| e.picker_set_group(&g, w));
    });
    ed.on_select_asset(|key| {
        with_ed(|e, w| e.select_asset(&key, w));
    });
    ed.on_asset_to_layer(|| {
        with_ed(|e, w| e.asset_to_layer(w));
    });
}

/// Built-in device catalog (read once).
fn catalog() -> &'static de_devices::catalog::Catalog {
    static C: std::sync::OnceLock<de_devices::catalog::Catalog> = std::sync::OnceLock::new();
    C.get_or_init(de_devices::catalog::Catalog::builtin)
}

/// Selection "Made for": no specific display or one from the catalog.
fn display_field(theme: &de_theme::Theme) -> Field {
    let mut options: Vec<String> = vec![edit::NO_LINK.into()];
    options.extend(catalog().models().iter().map(|m| m.id.clone()));
    let cur = &theme.meta.display;
    if !cur.is_empty() && !options.contains(cur) {
        options.push(cur.clone());
    }
    Field {
        key: "display",
        kind: FieldKind::Choice,
        value: if cur.is_empty() {
            edit::NO_LINK.into()
        } else {
            cur.clone()
        },
        options,
    }
}

fn display_label(id: &str) -> String {
    if id == edit::NO_LINK {
        return t("ed.display.any");
    }
    match catalog().models().iter().find(|m| m.id == id) {
        Some(m) => {
            let (a, b) = (m.framebuffer.width, m.framebuffer.height);
            format!("{} {}  ({} × {})", m.vendor, m.name, a.max(b), a.min(b))
        }
        None => id.to_string(),
    }
}

/// Display name of a custom property (name or identifier).
fn prop_title(p: &de_theme::model::UserProp) -> String {
    if p.label.trim().is_empty() {
        p.id.clone()
    } else {
        p.label.clone()
    }
}

fn ed_prop(i: usize, p: &de_theme::model::UserProp) -> EdProp {
    let (kind, min, max) = match &p.kind {
        PropKind::Color { .. } => (0, 0.0, 0.0),
        PropKind::Toggle { .. } => (1, 0.0, 0.0),
        PropKind::Slider { min, max, .. } => (2, *min, *max),
        PropKind::Text { .. } => (3, 0.0, 0.0),
    };
    let value = p.default_text();
    let swatch = parse_color(&value)
        .map(|[r, g, b, a]| slint::Color::from_argb_u8(a, r, g, b))
        .unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0));
    EdProp {
        index: i as i32,
        id: p.id.clone().into(),
        label: p.label.clone().into(),
        kind,
        kind_name: t(&format!("ed.prop.kind.{}", edit::prop_kind_key(&p.kind))).into(),
        value: value.into(),
        min: fmt_num(min).into(),
        max: fmt_num(max).into(),
        swatch,
    }
}

fn fmt_num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensors_fall_into_groups_in_natural_order() {
        assert_eq!(sensor_group(&format!("cpu.{}", "load")), "cpu");
        assert_eq!(sensor_group("cpu.core.3.load"), "cores");
        assert_eq!(sensor_group(&format!("cpu.{}", "fan")), "fan");
        assert_eq!(sensor_group("board.fan.2"), "fan");
        assert_eq!(sensor_group("gpu.fan.rpm"), "fan");
        assert_eq!(sensor_group("gpu.vram.used"), "gpu");
        assert_eq!(sensor_group("disk.C.free"), "disk");
        assert_eq!(sensor_group("drive.0.temp"), "disk");
        assert_eq!(sensor_group("uptime"), "system");
        for g in SENSOR_GROUPS {
            assert!(!t(&format!("ed.sg.{g}")).starts_with("ed."), "Text für {g}");
        }
        let mut ids = vec!["cpu.core.10.load", "cpu.core.2.load", "cpu.core.1.load"];
        ids.sort_by_key(|id| sensor_order(id));
        assert_eq!(
            ids,
            ["cpu.core.1.load", "cpu.core.2.load", "cpu.core.10.load"]
        );
    }

    #[test]
    fn file_names_from_theme_names() {
        assert_eq!(file_stem_for("Mein Theme"), "Mein Theme");
        assert_eq!(file_stem_for("CPU/GPU: 100%?"), "CPU_GPU_ 100%_");
        assert_eq!(file_stem_for("  ...  "), "Theme");
        assert_eq!(file_stem_for(""), "Theme");
    }

    #[test]
    fn template_is_valid() {
        let mut files = BTreeMap::new();
        files.insert("theme.json".to_string(), TEMPLATE.as_bytes().to_vec());
        assert!(Package::from_files(files).is_ok());
    }
}
