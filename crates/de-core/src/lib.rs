// SPDX-License-Identifier: GPL-3.0-or-later
//! Gemeinsame Daten von Display Engine: Einstellungen, Bibliothek, Playlists, Profile,
//! Zustimmungen und die Verbindung zwischen `de.exe` und dem Programm.
//!
//! Alles liegt als TOML im Einstellungsordner (`%APPDATA%\Display Engine`). Dateien werden
//! erst in eine Zwischendatei geschrieben und dann umbenannt, damit ein Absturz nichts zerstört.

pub mod autostart;
pub mod consent;
pub mod ipc;
pub mod library;
pub mod paths;
pub mod playlists;
pub mod profiles;
pub mod report;
pub mod routines;
pub mod settings;
mod store;

pub use store::{Loaded, StoreError};
