// SPDX-License-Identifier: GPL-3.0-or-later
//! Installer texts: `lang/<code>.json` (key → text), German is the source. If a key is missing,
//! English is used, then German. Half-translated languages are not offered for selection (see
//! [`available`]).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

static CURRENT: AtomicU8 = AtomicU8::new(0);
static VERSIONS: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

/// (Code as in Display Engine, name in the respective language, contents of the file)
pub const LANGS: [(&str, &str, &str); 14] = [
    ("de", "Deutsch", include_str!("../lang/de.json")),
    ("en", "English", include_str!("../lang/en.json")),
    ("es", "Español", include_str!("../lang/es.json")),
    ("fr", "Français", include_str!("../lang/fr.json")),
    ("it", "Italiano", include_str!("../lang/it.json")),
    ("ja", "日本語", include_str!("../lang/ja.json")),
    ("ko", "한국어", include_str!("../lang/ko.json")),
    ("nl", "Nederlands", include_str!("../lang/nl.json")),
    ("pl", "Polski", include_str!("../lang/pl.json")),
    (
        "pt-BR",
        "Português (Brasil)",
        include_str!("../lang/pt-BR.json"),
    ),
    ("ru", "Русский", include_str!("../lang/ru.json")),
    ("tr", "Türkçe", include_str!("../lang/tr.json")),
    ("zh-CN", "简体中文", include_str!("../lang/zh-CN.json")),
    ("zh-TW", "繁體中文", include_str!("../lang/zh-TW.json")),
];

/// From this proportion of translated texts onward, a language is offered for selection.
const MIN_COVERAGE: f32 = 0.9;

fn tables() -> &'static Vec<HashMap<String, String>> {
    static T: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();
    T.get_or_init(|| {
        LANGS
            .iter()
            .map(|(_, _, json)| {
                serde_json::from_str::<HashMap<String, String>>(json)
                    .map(|mut m| {
                        m.retain(|k, v| !k.starts_with('_') && !v.trim().is_empty());
                        m
                    })
                    .unwrap_or_default()
            })
            .collect()
    })
}

/// Language by its number in [`LANGS`].
pub fn set(index: usize) {
    CURRENT.store(index.min(LANGS.len() - 1) as u8, Ordering::Relaxed);
}

pub fn current() -> usize {
    CURRENT.load(Ordering::Relaxed) as usize
}

fn coverage(i: usize) -> f32 {
    let tb = tables();
    let de = &tb[0];
    let have = tb[i].keys().filter(|k| de.contains_key(*k)).count();
    have as f32 / de.len().max(1) as f32
}

/// Numbers of the languages offered for selection: German, English and sufficiently translated
/// ones.
pub fn available() -> Vec<usize> {
    (0..LANGS.len())
        .filter(|i| *i < 2 || coverage(*i) >= MIN_COVERAGE)
        .collect()
}

/// Like `available`, but the language itself if it is translated, otherwise English.
pub fn usable(index: usize) -> usize {
    if available().contains(&index) {
        index
    } else {
        1
    }
}

/// Versions for `{old}` (installed) and `{new}` (this installer).
pub fn set_versions(old: &str, new: &str) {
    if let Ok(mut v) = VERSIONS.lock() {
        *v = (old.to_string(), new.to_string());
    }
}

pub fn tr(key: &str) -> String {
    let tb = tables();
    let cur = current();
    let s = tb[cur]
        .get(key)
        .or_else(|| tb[1].get(key))
        .or_else(|| tb[0].get(key))
        .map(String::as_str)
        .unwrap_or(key);
    if !s.contains('{') {
        return s.to_string();
    }
    let v = VERSIONS.lock().map(|v| v.clone()).unwrap_or_default();
    s.replace("{old}", &v.0).replace("{new}", &v.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_in_the_ui_and_code_has_both_languages() {
        let sources = [
            include_str!("../ui/setup.slint"),
            include_str!("main.rs"),
            include_str!("install.rs"),
        ];
        let mut missing = Vec::new();
        for src in sources {
            for pat in ["T.tr(\"", "tr(\"", "\"p.", "\"row.", "\"err."] {
                for part in src.split(pat).skip(1) {
                    let Some(end) = part.find('"') else { continue };
                    let key = match pat.strip_prefix('"') {
                        Some(prefix) => format!("{prefix}{}", &part[..end]),
                        None => part[..end].to_string(),
                    };
                    if !key.contains('.') || key.contains(' ') || key.contains('{') {
                        continue;
                    }
                    if !tables()[0].contains_key(&key) || !tables()[1].contains_key(&key) {
                        missing.push(key);
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "fehlen: {missing:?}");
        assert_eq!(
            tables()[0].len(),
            tables()[1].len(),
            "DE und EN haben verschiedene Schlüssel"
        );
    }

    #[test]
    fn translations_only_use_known_keys_and_placeholders() {
        for (i, (code, _, json)) in LANGS.iter().enumerate() {
            let m: HashMap<String, String> =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("lang/{code}.json: {e}"));
            for (k, v) in &m {
                if k.starts_with('_') || v.trim().is_empty() {
                    continue;
                }
                let src = tables()[0]
                    .get(k)
                    .unwrap_or_else(|| panic!("lang/{code}.json: unbekannter Schlüssel {k}"));
                for p in ["{old}", "{new}"] {
                    assert_eq!(src.contains(p), v.contains(p), "lang/{code}.json {k}: {p}");
                }
            }
            let _ = i;
        }
    }

    #[test]
    fn versions_fill_placeholders() {
        set_versions("0.1.0", "0.2.0");
        assert!(tr("in.sub_update").contains("0.1.0") && tr("in.sub_update").contains("0.2.0"));
    }
}
