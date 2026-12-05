// SPDX-License-Identifier: GPL-3.0-or-later
//! Laden und sicheres Speichern von TOML-Dateien.

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("„{path}“ lässt sich nicht schreiben: {message}")]
    Write { path: PathBuf, message: String },
}

/// Ergebnis des Ladens. `recovered` nennt die Sicherung, falls die Datei kaputt war.
pub struct Loaded<T> {
    pub value: T,
    pub recovered: Option<PathBuf>,
}

/// Lädt `path`. Fehlt die Datei, gibt es die Vorgabe. Ist sie kaputt, wird sie als
/// `<name>.kaputt.toml` beiseitegelegt (nie gelöscht) und die Vorgabe geliefert.
pub(crate) fn load<T: DeserializeOwned + Default>(path: &Path) -> Loaded<T> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Loaded {
            value: T::default(),
            recovered: None,
        };
    };
    match toml::from_str(&text) {
        Ok(value) => Loaded {
            value,
            recovered: None,
        },
        Err(_) => {
            let backup = path.with_extension("kaputt.toml");
            let _ = std::fs::rename(path, &backup);
            Loaded {
                value: T::default(),
                recovered: Some(backup),
            }
        }
    }
}

pub(crate) fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let err = |message: String| StoreError::Write {
        path: path.to_path_buf(),
        message,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| err(e.to_string()))?;
    }
    let text = toml::to_string_pretty(value).map_err(|e| err(e.to_string()))?;
    let tmp = path.with_extension("toml.neu");
    std::fs::write(&tmp, text).map_err(|e| err(e.to_string()))?;
    std::fs::rename(&tmp, path).map_err(|e| err(e.to_string()))
}
