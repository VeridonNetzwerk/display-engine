// SPDX-License-Identifier: GPL-3.0-or-later
//! Term groups for "Discover": the same thing in several languages and spellings ("Dunkelblau",
//! "dark blue", "bleu foncé", "navy").
//!
//! The groups are maintained by the theme review (page "Terms") and sent in `index.json` with
//! (`terms`). The themes' answers and keywords stay as they were typed. Only here are they mapped:
//! - **Search:** A theme with "Dunkelblau" can also be found with "dark blue" or "navy",
//!   regardless of which language is set.
//! - **Display:** The name in your own language, otherwise English, otherwise as typed.
//! - **Filter:** Same group = same answer (counted together).

use crate::store::fold_key;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

/// At most this many groups and spellings per group (protection against broken lists).
const MAX_GROUPS: usize = 5000;
const MAX_ALIASES: usize = 40;

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Group {
    pub id: String,
    /// Name per language (`de`, `en`, `pt-BR` …).
    pub names: BTreeMap<String, String>,
    /// Further spellings in any language.
    pub aliases: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Terms {
    groups: Vec<Group>,
    /// `fold_key` of each spelling → number of the group.
    by_key: HashMap<String, usize>,
}

impl Terms {
    pub fn new(groups: Vec<Group>) -> Self {
        let mut t = Terms::default();
        for mut g in groups.into_iter().take(MAX_GROUPS) {
            if g.id.is_empty() || g.id.len() > 64 {
                continue;
            }
            g.names.retain(|k, v| k.len() <= 8 && !v.trim().is_empty());
            g.names.values_mut().for_each(|v| *v = clip(v));
            g.aliases.retain(|a| !a.trim().is_empty());
            g.aliases.truncate(MAX_ALIASES);
            g.aliases.iter_mut().for_each(|v| *v = clip(v));
            let i = t.groups.len();
            for w in g.names.values().chain(g.aliases.iter()) {
                let k = fold_key(w);
                // A spelling belongs to the first group that names it.
                if !k.is_empty() {
                    t.by_key.entry(k).or_insert(i);
                }
            }
            t.groups.push(g);
        }
        t
    }

    fn group(&self, value: &str) -> Option<&Group> {
        self.by_key.get(&fold_key(value)).map(|i| &self.groups[*i])
    }

    /// Key for merging: the group, otherwise the text itself (like `fold_key`).
    pub fn key(&self, value: &str) -> String {
        match self.by_key.get(&fold_key(value)) {
            Some(i) => format!("@{}", self.groups[*i].id),
            None => fold_key(value),
        }
    }

    /// Display in the language `lang` (file code like `pt-BR`), otherwise English, otherwise as
    /// typed.
    pub fn label(&self, value: &str, lang: &str) -> String {
        self.group(value)
            .and_then(|g| g.names.get(lang).or_else(|| g.names.get("en")))
            .cloned()
            .unwrap_or_else(|| value.to_string())
    }

    /// All names and spellings of the group of `value` (empty without a group), for the search.
    pub fn expand(&self, value: &str) -> Vec<String> {
        self.group(value)
            .map(|g| g.names.values().chain(g.aliases.iter()).cloned().collect())
            .unwrap_or_default()
    }
}

fn clip(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(60).collect()
}

static TERMS: RwLock<Option<Terms>> = RwLock::new(None);

/// Take over groups from the loaded list.
pub fn set(groups: Vec<Group>) {
    if let Ok(mut t) = TERMS.write() {
        *t = Some(Terms::new(groups));
    }
}

/// Work with the current groups (without list: no groups).
pub fn with<R>(f: impl FnOnce(&Terms) -> R) -> R {
    let guard = TERMS.read().ok();
    match guard.as_ref().and_then(|g| g.as_ref()) {
        Some(t) => f(t),
        None => f(&Terms::default()),
    }
}

/// [`Terms::label`] in the set language.
pub fn label(value: &str) -> String {
    let lang = crate::i18n::code();
    with(|t| t.label(value, lang))
}

/// [`Terms::key`] with the current groups.
pub fn key(value: &str) -> String {
    with(|t| t.key(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms() -> Terms {
        Terms::new(vec![
            Group {
                id: "darkblue".into(),
                names: [
                    ("de", "Dunkelblau"),
                    ("en", "Dark blue"),
                    ("fr", "Bleu foncé"),
                ]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into(),
                aliases: vec!["navy".into(), "Marineblau".into()],
            },
            Group {
                id: "".into(),
                ..Default::default()
            },
        ])
    }

    #[test]
    fn spellings_in_any_language_are_one_group() {
        let t = terms();
        assert_eq!(t.key("dunkel-blau"), "@darkblue");
        assert_eq!(t.key("DARK BLUE"), "@darkblue");
        assert_eq!(t.key("Navy"), "@darkblue");
        assert_eq!(t.key("Bleu fonce"), "@darkblue");
        assert_eq!(t.key("Hellblau"), "hellblau");
    }

    #[test]
    fn label_follows_language_then_english_then_original() {
        let t = terms();
        assert_eq!(t.label("navy", "de"), "Dunkelblau");
        assert_eq!(t.label("navy", "fr"), "Bleu foncé");
        assert_eq!(t.label("navy", "ja"), "Dark blue");
        assert_eq!(t.label("Türkis-Grün", "en"), "Türkis-Grün");
    }

    #[test]
    fn expand_lists_every_spelling() {
        let e = terms().expand("dark blue");
        assert!(e.contains(&"Dunkelblau".to_string()) && e.contains(&"navy".to_string()));
        assert!(terms().expand("rot").is_empty());
    }
}
