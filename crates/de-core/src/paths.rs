// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the Display Engine stores its files.

use std::path::PathBuf;

/// Settings directory. `DISPLAY_ENGINE_CONFIG_DIR` overrides it (for tests and portable use).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DISPLAY_ENGINE_CONFIG_DIR") {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Display Engine"))
}
