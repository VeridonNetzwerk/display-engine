// SPDX-License-Identifier: GPL-3.0-or-later
//! Bibliothek: was der Nutzer hinzugefügt hat, mit Platzierung je Eintrag.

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
    /// `path` ist ein Ordner, dessen Bilder nacheinander gezeigt werden.
    Slideshow,
    /// Webseite oder lokale HTML-Datei; Adresse in `address`.
    Web,
    /// Gespiegeltes Programmfenster; `address` ist `programm.exe|Fenstertitel`.
    Window,
    /// Eigenes Theme (`.detheme`) mit Live-Werten.
    Theme,
}

impl Kind {
    pub fn is_animated(self) -> bool {
        !matches!(self, Kind::Image)
    }
}

/// Bildfilter je Eintrag (Umsetzung in `de-render`).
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

/// Bildschirmkante, über die die Maus auf ein fest gelegtes Fenster geht.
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
    /// Prozent, 10–1000.
    #[serde(default = "hundred")]
    pub zoom: u32,
    #[serde(default)]
    pub offset: (i32, i32),
    /// Durchsichtiges Bild (PNG), das über allem liegt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<PathBuf>,
    /// Diashow: Sekunden je Bild.
    #[serde(default = "ten")]
    pub interval: u32,
    /// Webseite: Adresse. Fenster: `programm.exe|Titel`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Webseite und Fenster: Bilder pro Sekunde (1–30).
    #[serde(default = "five")]
    pub rate: u32,
    /// Waagerecht spiegeln (links ↔ rechts).
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror_h: bool,
    /// Senkrecht spiegeln (oben ↔ unten).
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirror_v: bool,
    #[serde(default, skip_serializing_if = "is_no_filter")]
    pub filter: Filter,
    /// GIF und Video: Geschwindigkeit in Prozent (25–400).
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub speed: u32,
    /// Theme: Werte eigener Eigenschaften (`id` → Wert als Text).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub props: std::collections::BTreeMap<String, String>,
    /// Favorit (privat, nur in dieser Bibliothek).
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
    /// Einpassung selbst gewählt. Sonst zeigen Themes sich ganz („Einpassen“): ein Theme in
    /// anderem Seitenverhältnis als das Display würde mit „Füllen“ abgeschnitten.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fit_chosen: bool,
    /// Fenster: liegt fest auf dem Display, in dessen Größe und mit der Maus bedienbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    /// Festes Fenster: Programm, das gestartet wird, wenn es nicht offen ist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<String>,
    #[serde(default, skip_serializing_if = "is_default_edge")]
    pub edge: CursorEdge,
}

impl Item {
    /// Fest aufs Display gelegtes Programmfenster?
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
    /// Anzeigename: Dateiname ohne Endung, bei Webseiten die Adresse ohne `https://`,
    /// bei Fenstern der Fenstertitel.
    pub fn title(&self) -> String {
        if let Some(a) = &self.address {
            return match self.kind {
                Kind::Window => {
                    let (exe, title) = a.split_once('|').unwrap_or(("", a.as_str()));
                    if title.trim().is_empty() {
                        // Ohne Titel: Programmname ohne „.exe“.
                        Path::new(exe)
                            .file_stem()
                            .map_or(exe.to_string(), |s| s.to_string_lossy().into_owned())
                    } else {
                        title.to_string()
                    }
                }
                _ => {
                    let t = a.trim();
                    // Lokale HTML-Datei: nur der Dateiname ohne Endung.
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

/// Dateiendungen, die die Bibliothek als Bild aufnimmt.
pub const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];
pub const GIF_EXTENSIONS: [&str; 1] = ["gif"];
/// Videoformate, die Windows ohne Zusatzsoftware abspielen kann (je nach Codec in der Datei).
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

/// Art einer Datei nach ihrer Endung; `None` für alles, was die Bibliothek nicht aufnimmt.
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

    /// Fügt ein Bild, GIF oder Video hinzu. Gibt es den Pfad schon, kommt dessen ID zurück.
    /// `None`, wenn die Datei keine unterstützte Art hat.
    pub fn add(&mut self, path: &Path) -> Option<u64> {
        let kind = kind_for(path)?;
        Some(self.insert(path, kind))
    }

    /// Fügt einen Ordner als Diashow hinzu. `None`, wenn es kein Ordner ist.
    pub fn add_slideshow(&mut self, dir: &Path) -> Option<u64> {
        if !dir.is_dir() {
            return None;
        }
        Some(self.insert(dir, Kind::Slideshow))
    }

    /// Fügt eine Webseite (Adresse oder Pfad einer HTML-Datei) hinzu.
    pub fn add_web(&mut self, address: &str) -> Option<u64> {
        self.insert_address(address, Kind::Web)
    }

    /// Fügt ein Programmfenster hinzu (`programm.exe|Titel`).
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

    /// Fügt alle Bilder, GIFs und Videos eines Ordners hinzu (nicht rekursiv, nach Name sortiert).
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
