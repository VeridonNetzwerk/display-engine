// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared data from Display Engine: settings, library, profiles, consents and the connection
//! between `de.exe` and the program.
//!
//! Everything is stored as TOML in the settings directory (`%APPDATA%\Display Engine`). Files are
//! first written to an intermediate file and then renamed, so that a crash does not destroy
//! anything.

pub mod autostart;
pub mod consent;
pub mod ipc;
pub mod library;
pub mod paths;
pub mod profiles;
pub mod report;
pub mod routines;
pub mod settings;
mod store;

pub use store::{Loaded, StoreError};
