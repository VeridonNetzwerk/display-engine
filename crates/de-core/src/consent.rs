// SPDX-License-Identifier: GPL-3.0-or-later
//! User consent to describe unverified devices – stored per device identifier.

use crate::store::{self, Loaded, StoreError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Consent {
    #[serde(default)]
    pub serials: Vec<String>,
}

impl Consent {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("consent.toml")
    }

    pub fn load(dir: &Path) -> Loaded<Consent> {
        store::load(&Self::file(dir))
    }

    pub fn has(&self, key: &str) -> bool {
        self.serials.iter().any(|s| s == key)
    }

    /// Remembers the consent and saves it immediately.
    pub fn grant(&mut self, dir: &Path, key: &str) -> Result<(), StoreError> {
        if !self.has(key) {
            self.serials.push(key.to_string());
        }
        store::save(&Self::file(dir), self)
    }
}
