// SPDX-License-Identifier: GPL-3.0-or-later
//! Library: what the user has added, with placement per entry.

use crate::store::{self, Loaded, StoreError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Fill,
    Contain,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Image,
    Gif,
    Video,
    /// `path` is a folder whose images are shown one after another.
    Slideshow,
    /// Web page or local HTML file; address in `address`.
    Web,
    /// Mirrored program window; `address` is `programm.exe|window title`.
    Window,
    /// Own theme (`.detheme`) with live values.
    Theme,
}

impl Kind {
    pub fn is_animated(self) -> bool {
        !matches!(self, Kind::Image)
    }
}

/// Image filter per entry (implemented in `de-render`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    #[default]
    None,
    Gray,
    Sepia,
    Invert,
    Warm,
    Cool,
    Vivid,
    Faded,
}

/// Screen edge over which the mouse goes to a fixed window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorEdge {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub fit: Fit,
    /// Percent, 10–1000.
    #[serde(default = "hundred")]
    pub zoom: u32,
    #[serde(default)]
    pub offset: (i32, i32),
    /// Transparent image (PNG) that lies over everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<PathBuf>,
    /// Slideshow: seconds per image.
    #[serde(default = "ten")]
    pub interval: u32,
    /// Web page: address. Window: `programm.exe|title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Web page and window: images per second (1–30).
    #[serde(default = "five")]
    pub rate: u32,
    /// Mirror horizontally (left ↔ right).
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror_h: bool,
    /// Mirror vertically (top ↔ bottom).
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror_v: bool,
    #[serde(default, skip_serializing_if = "is_no_filter")]
    pub filter: Filter,
    /// GIF and video: speed in percent (25–400).
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub speed: u32,
    /// Theme: values of own properties (`id` → value as text).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub props: std::collections::BTreeMap<String, String>,
    /// Favorite (private, only in this library).
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
    /// Fit chosen by yourself. Otherwise themes show themselves fully ("Fit"): a theme in a
    /// different aspect ratio than the display would be cropped with "Fill".
    #[serde(default, skip_serializing_if = "is_false")]
    pub fit_chosen: bool,
    /// Window: lies fixed on the display, in its size and operable with the mouse.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    /// Fixed window: program that is started when it is not open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    #[serde(default, skip_serializing_if = "is_default_edge")]
    pub edge: CursorEdge,
}

impl Item {
    /// Program window placed fixed on the display?
    pub fn is_docked(&self) -> bool {
        self.kind == Kind::Window && self.pinned
    }
}

fn is_default_edge(e: &CursorEdge) -> bool {
    *e == CursorEdge::Bottom
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_no_filter(f: &Filter) -> bool {
    *f == Filter::None
}

fn is_hundred(v: &u32) -> bool {
    *v == 100
}

fn hundred() -> u32 {
    100
}

fn ten() -> u32 {
    10
}

fn five() -> u32 {
    5
}

impl Item {
    /// Display name: file name without extension, for web pages the address without `https://`, for
    /// windows the window title.
    pub fn title(&self) -> String {
        if let Some(a) = &self.address {
            return match self.kind {
                Kind::Window => {
                    let (exe, title) = a.split_once('|').unwrap_or(("", a.as_str()));
                    if title.trim().is_empty() {
                        // Without title: program name without ".exe".
                        Path::new(exe)
                            .file_stem()
                            .map_or(exe.to_string(), |s| s.to_string_lossy().into_owned())
                    } else {
                        title.to_string()
                    }
                }
                _ => {
                    let t = a.trim();
                    // Local HTML file: only the file name without extension.
                    if let Some(f) = t.strip_prefix("file:///") {
                        let name = f.rsplit('/').next().unwrap_or(f).replace("%20", " ");
                        return Path::new(&name)
                            .file_stem()
                            .map_or(name.clone(), |s| s.to_string_lossy().into_owned());
                    }
                    let t = t
                        .strip_prefix("https://")
                        .or_else(|| t.strip_prefix("http://"))
                        .unwrap_or(t);
                    let t = t.strip_prefix("www.").unwrap_or(t);
                    t.trim_end_matches('/').to_string()
                }
            };
        }
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    next_id: u64,
    pub items: Vec<Item>,
}

/// File extensions that the library accepts as an image.
pub const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
pub const GIF_EXTENSIONS: [&str; 1] = ["gif"];
/// Video formats that Windows can play without additional software (depending on the codec in the
/// file).
pub const VIDEO_EXTENSIONS: [&str; 6] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv"];
pub const THEME_EXTENSIONS: [&str; 1] = ["detheme"];

fn has_ext(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub fn is_image(path: &Path) -> bool {
    has_ext(path, &IMAGE_EXTENSIONS)
}

/// Type of a file according to its extension; `None` for everything the library does not accept.
pub fn kind_for(path: &Path) -> Option<Kind> {
    if is_image(path) {
        Some(Kind::Image)
    } else if has_ext(path, &GIF_EXTENSIONS) {
        Some(Kind::Gif)
    } else if has_ext(path, &VIDEO_EXTENSIONS) {
        Some(Kind::Video)
    } else if has_ext(path, &THEME_EXTENSIONS) {
        Some(Kind::Theme)
    } else {
        None
    }
}

impl Library {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("library.toml")
    }

    pub fn load(dir: &Path) -> Loaded<Library> {
        let mut l: Loaded<Library> = store::load(&Self::file(dir));
        let max = l.value.items.iter().map(|i| i.id).max().unwrap_or(0);
        l.value.next_id = l.value.next_id.max(max + 1);
        for i in &mut l.value.items {
            if i.kind == Kind::Theme && !i.fit_chosen && i.fit == Fit::Fill {
                i.fit = Fit::Contain;
            }
            i.zoom = i.zoom.clamp(10, 1000);
            i.interval = i.interval.clamp(1, 3600);
            i.rate = i.rate.clamp(1, 30);
        }
        l
    }

    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&Self::file(dir), self)
    }

    /// Adds an image, GIF or video. If the path already exists, its ID is returned.
    /// `None` if the file has no supported type.
    pub fn add(&mut self, path: &Path) -> Option<u64> {
        let kind = kind_for(path)?;
        Some(self.insert(path, kind))
    }

    /// Adds a folder as a slideshow. `None` if it is not a folder.
    pub fn add_slideshow(&mut self, dir: &Path) -> Option<u64> {
        if !dir.is_dir() {
            return None;
        }
        Some(self.insert(dir, Kind::Slideshow))
    }

    /// Adds a web page (address or path of an HTML file).
    pub fn add_web(&mut self, address: &str) -> Option<u64> {
        self.insert_address(address, Kind::Web)
    }

    /// Adds a program window (`programm.exe|title`).
    pub fn add_window(&mut self, spec: &str) -> Option<u64> {
        self.insert_address(spec, Kind::Window)
    }

    fn insert_address(&mut self, address: &str, kind: Kind) -> Option<u64> {
        let a = address.trim();
        if a.is_empty() {
            return None;
        }
        if let Some(i) = self
            .items
            .iter()
            .find(|i| i.kind == kind && i.address.as_deref() == Some(a))
        {
            return Some(i.id);
        }
        let id = self.insert(Path::new(""), kind);
        if let Some(i) = self.get_mut(id) {
            i.address = Some(a.to_string());
        }
        Some(id)
    }

    fn insert(&mut self, path: &Path, kind: Kind) -> u64 {
        if !matches!(kind, Kind::Web | Kind::Window)
            && let Some(i) = self.items.iter().find(|i| i.path == path && i.kind == kind)
        {
            return i.id;
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.items.push(Item {
            id,
            path: path.to_path_buf(),
            kind,
            fit: if kind == Kind::Theme {
                Fit::Contain
            } else {
                Fit::Fill
            },
            zoom: 100,
            offset: (0, 0),
            foreground: None,
            interval: ten(),
            address: None,
            rate: five(),
            mirror_h: false,
            mirror_v: false,
            filter: Filter::None,
            speed: hundred(),
            props: Default::default(),
            favorite: false,
            fit_chosen: false,
            pinned: false,
            launch: None,
            edge: CursorEdge::Bottom,
        });
        id
    }

    /// Adds all images, GIFs and videos of a folder (not recursive, sorted by name).
    pub fn add_folder(&mut self, dir: &Path) -> std::io::Result<Vec<u64>> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && kind_for(p).is_some())
            .collect();
        files.sort();
        Ok(files.iter().filter_map(|p| self.add(p)).collect())
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let n = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != n
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }
}
