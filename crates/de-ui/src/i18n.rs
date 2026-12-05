// SPDX-License-Identifier: GPL-3.0-or-later
//! Übersetzungen: `lang/de.json` und `lang/en.json` (Schlüssel → Text).
//! Platzhalter im Text: `{name}`, ersetzt mit [`tf`].

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

pub const DE_JSON: &str = include_str!("../lang/de.json");
pub const EN_JSON: &str = include_str!("../lang/en.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    De = 0,
    En = 1,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

fn tables() -> &'static [HashMap<String, String>; 2] {
    static T: OnceLock<[HashMap<String, String>; 2]> = OnceLock::new();
    T.get_or_init(|| {
        [
            serde_json::from_str(DE_JSON).expect("lang/de.json ist gültiges JSON"),
            serde_json::from_str(EN_JSON).expect("lang/en.json ist gültiges JSON"),
        ]
    })
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::De
    }
}

/// Text zum Schlüssel in der aktuellen Sprache. Fehlt er, kommt Deutsch, sonst der Schlüssel.
pub fn t(key: &str) -> String {
    let tb = tables();
    tb[current() as usize]
        .get(key)
        .or_else(|| tb[0].get(key))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

/// Wie [`t`], ersetzt `{name}` durch Werte.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    let mut s = t(key);
    for (k, v) in args {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}
