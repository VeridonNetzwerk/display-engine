// SPDX-License-Identifier: GPL-3.0-or-later
//! Wo Display Engine seine Dateien ablegt.

use std::path::PathBuf;

/// Einstellungsordner. `DISPLAY_ENGINE_CONFIG_DIR` überschreibt ihn (für Tests und portable Nutzung).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DISPLAY_ENGINE_CONFIG_DIR") {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Display Engine"))
}
