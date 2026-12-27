// SPDX-License-Identifier: GPL-3.0-or-later
//! Geräte-Katalog: eine TOML-Datei je Modell, eingebettet und von Platte ladbar.

use serde::Deserialize;
use std::borrow::Cow;
use std::path::Path;

mod builtin {
    include!(concat!(env!("OUT_DIR"), "/builtin_catalog.rs"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct UsbId {
    pub vid: u16,
    pub pid: u16,
}

/// Treiberfamilie. Neue Modelle einer bekannten Familie brauchen nur eine Katalog-Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    TurzxUsb,
    /// Turing Smart Screen 3,5" Rev. A (seriell)
    TuringRevA,
    /// XuanFang 3,5" Rev. B (seriell)
    TuringRevB,
    /// Turing 2,1" / 5" / 8,8" Rev. C (seriell)
    TuringRevC,
    /// Kipye Qiye 3,5" Rev. D (seriell)
    TuringRevD,
    /// WeAct Studio Display FS 3,5" (seriell)
    WeactA,
    /// WeAct Studio Display FS 0,96" (seriell)
    WeactB,
    /// Thermalright mit eigenem Bulk-Protokoll (USB, WinUSB)
    ThermalrightBulk,
    LianLiAio,
    LianLiTl,
    CorsairLcd,
}

impl Family {
    /// Hängt das Display an einem COM-Port statt direkt am USB?
    pub fn is_serial(self) -> bool {
        !matches!(self, Family::TurzxUsb | Family::ThermalrightBulk) && !self.is_hid()
    }

    /// Meldet sich das Display als HID-Gerät?
    pub fn is_hid(self) -> bool {
        matches!(
            self,
            Family::LianLiAio | Family::LianLiTl | Family::CorsairLcd
        )
    }
}

/// Wie gut ein Modell geprüft ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Mit Display Engine am Gerät geprüft.
    Bestaetigt,
    /// Ein anderes Projekt hat es am Gerät geprüft (Quelle in `sources`).
    ExternBestaetigt,
    /// Nur aus Dokumentation oder Mitschnitten bekannt.
    Ungeprueft,
}

impl Status {
    pub fn label_de(self) -> &'static str {
        match self {
            Status::Bestaetigt => "bestätigt",
            Status::ExternBestaetigt => "extern bestätigt",
            Status::Ungeprueft => "ungeprüft",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub id: String,
    pub vendor: String,
    pub name: String,
    pub family: Family,
    pub usb: Option<UsbId>,
    /// Größe des Bildspeichers in seiner eigenen Ausrichtung.
    pub framebuffer: Size,
    /// Sichtbarer Bereich im Bildspeicher (der Rest liegt hinter dem Rahmen).
    pub visible: Rect,
    /// Pflichtbreite für JPEG-Bilder, falls sie von der Bildspeicherbreite abweicht.
    pub jpeg_width: Option<u32>,
    /// Seriennummern (Anfang genügt), an denen das Modell erkannt wird. Leer: VID/PID reicht.
    pub usb_serial: Vec<String>,
    pub status: Status,
    pub sources: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModel {
    id: String,
    vendor: String,
    name: String,
    family: Family,
    status: Status,
    sources: Vec<String>,
    notes: Option<String>,
    usb: Option<UsbId>,
    framebuffer: Size,
    visible: Option<Rect>,
    jpeg_width: Option<u32>,
    #[serde(default)]
    usb_serial: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("Katalog-Datei {file}: {message}")]
    Invalid { file: String, message: String },
    #[error("Katalog-Ordner {dir} lässt sich nicht lesen: {source}")]
    Io { dir: String, source: std::io::Error },
    #[error("Modell-ID {id:?} kommt doppelt vor ({file})")]
    Duplicate { id: String, file: String },
}

fn parse(file: &str, text: &str) -> Result<Model, CatalogError> {
    let invalid = |message: String| CatalogError::Invalid {
        file: file.to_string(),
        message,
    };
    let raw: RawModel = toml::from_str(text).map_err(|e| invalid(e.message().to_string()))?;
    let fb = raw.framebuffer;
    if fb.width == 0 || fb.height == 0 {
        return Err(invalid("framebuffer darf nicht 0 sein".into()));
    }
    let visible = raw.visible.unwrap_or(Rect {
        x: 0,
        y: 0,
        width: fb.width,
        height: fb.height,
    });
    if visible.width == 0
        || visible.height == 0
        || visible.x + visible.width > fb.width
        || visible.y + visible.height > fb.height
    {
        return Err(invalid(
            "visible liegt nicht vollständig im framebuffer".into(),
        ));
    }
    if raw.sources.is_empty() {
        return Err(invalid("sources darf nicht leer sein".into()));
    }
    Ok(Model {
        id: raw.id,
        vendor: raw.vendor,
        name: raw.name,
        family: raw.family,
        usb: raw.usb,
        framebuffer: fb,
        visible,
        jpeg_width: raw.jpeg_width,
        usb_serial: raw.usb_serial,
        status: raw.status,
        sources: raw.sources,
        notes: raw.notes,
    })
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    models: Vec<Model>,
}

impl Catalog {
    fn from_files<'a>(
        files: impl IntoIterator<Item = (String, Cow<'a, str>)>,
    ) -> Result<Self, CatalogError> {
        let mut models: Vec<Model> = Vec::new();
        for (file, text) in files {
            let m = parse(&file, &text)?;
            if models.iter().any(|o| o.id == m.id) {
                return Err(CatalogError::Duplicate { id: m.id, file });
            }
            models.push(m);
        }
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(Catalog { models })
    }

    /// Der im Programm eingebettete Katalog.
    pub fn builtin() -> Self {
        Self::from_files(
            builtin::BUILTIN
                .iter()
                .map(|(f, t)| (f.to_string(), Cow::Borrowed(*t))),
        )
        .expect("eingebetteter Katalog ist gültig (von Tests geprüft)")
    }

    /// Lädt alle `*.toml` aus `dir` und seinen direkten Unterordnern.
    pub fn load_dir(dir: &Path) -> Result<Self, CatalogError> {
        let io = |source| CatalogError::Io {
            dir: dir.display().to_string(),
            source,
        };
        let mut paths = Vec::new();
        for e in std::fs::read_dir(dir).map_err(io)? {
            let p = e.map_err(io)?.path();
            if p.is_dir() {
                for f in std::fs::read_dir(&p).map_err(io)? {
                    paths.push(f.map_err(io)?.path());
                }
            } else {
                paths.push(p);
            }
        }
        paths.retain(|p| p.extension().is_some_and(|e| e == "toml"));
        paths.sort();
        let mut files = Vec::new();
        for p in paths {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let text = std::fs::read_to_string(&p).map_err(|e| CatalogError::Invalid {
                file: name.clone(),
                message: e.to_string(),
            })?;
            files.push((name, Cow::Owned(text)));
        }
        Self::from_files(files)
    }

    pub fn models(&self) -> &[Model] {
        &self.models
    }

    /// Modell zu einer USB-Kennung. Modelle mit Seriennummer-Liste passen nur, wenn die
    /// Seriennummer passt; sie gehen den anderen vor. Ein Modell ohne `usb`, aber mit
    /// Seriennummern, passt an der Seriennummer allein.
    pub fn match_usb(&self, vid: u16, pid: u16, serial: Option<&str>) -> Option<&Model> {
        let same = |m: &&Model| match m.usb {
            Some(u) => u.vid == vid && u.pid == pid,
            None => !m.usb_serial.is_empty(),
        };
        self.models
            .iter()
            .filter(same)
            .find(|m| {
                !m.usb_serial.is_empty()
                    && serial
                        .is_some_and(|s| m.usb_serial.iter().any(|p| s.starts_with(p.as_str())))
            })
            .or_else(|| {
                self.models
                    .iter()
                    .filter(same)
                    .find(|m| m.usb_serial.is_empty())
            })
    }

    pub fn find(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id.eq_ignore_ascii_case(id))
    }

    /// Ähnliche Modell-IDs für eine unbekannte Eingabe (höchstens fünf).
    pub fn suggest(&self, query: &str) -> Vec<&str> {
        let q = query.to_ascii_lowercase();
        let mut scored: Vec<(usize, &str)> = self
            .models
            .iter()
            .filter_map(|m| {
                let id = m.id.as_str();
                if id.contains(&q) {
                    Some((0, id))
                } else {
                    let d = edit_distance(&q, id);
                    (d <= 4).then_some((d, id))
                }
            })
            .collect();
        scored.sort();
        scored.into_iter().take(5).map(|(_, id)| id).collect()
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != *cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}
