// SPDX-License-Identifier: GPL-3.0-or-later
//! Jeder benutzte Schlüssel existiert in beiden Sprachen, und beide haben dieselben Schlüssel.

use de_ui::i18n::{self, DE_JSON, EN_JSON, Lang};
use std::collections::{BTreeMap, BTreeSet};

fn keys(json: &str) -> BTreeSet<String> {
    serde_json::from_str::<BTreeMap<String, String>>(json)
        .unwrap()
        .into_keys()
        .collect()
}

fn looks_like_key(k: &str) -> bool {
    let mut parts = k.split('.');
    let ok = |p: Option<&str>| {
        p.is_some_and(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// Sucht `T.tr("…"` in .slint und Zeichenketten der Form `"bereich.schluessel"` im Rust-Code.
fn used_keys() -> BTreeSet<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out = BTreeSet::new();
    fn files(dir: &std::path::Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, ext, out);
            } else if p.extension().and_then(|x| x.to_str()) == Some(ext) {
                out.push(p);
            }
        }
    }
    for (dir, ext, pre) in [("ui", "slint", "T.tr(\""), ("src", "rs", "\"")] {
        let mut list = Vec::new();
        files(&root.join(dir), ext, &mut list);
        for p in list {
            let text = std::fs::read_to_string(&p).unwrap();
            for (i, _) in text.match_indices(pre) {
                let rest = &text[i + pre.len()..];
                if let Some(end) = rest.find('"') {
                    let k = &rest[..end];
                    if looks_like_key(k) {
                        out.insert(k.to_string());
                    }
                }
            }
        }
    }
    // Rust-Dateinamen u. Ä. sind keine Schlüssel.
    out.retain(|k| {
        ![".rs", ".png", ".json", ".exe", ".xml", ".detheme"]
            .iter()
            .any(|e| k.ends_with(e))
            && k.starts_with(|c: char| c.is_ascii_lowercase())
    });
    out
}

#[test]
fn both_languages_have_the_same_keys() {
    let (de, en) = (keys(DE_JSON), keys(EN_JSON));
    let only_de: Vec<_> = de.difference(&en).collect();
    let only_en: Vec<_> = en.difference(&de).collect();
    assert!(
        only_de.is_empty() && only_en.is_empty(),
        "nur DE: {only_de:?}, nur EN: {only_en:?}"
    );
}

#[test]
fn every_used_key_exists() {
    let de = keys(DE_JSON);
    let used = used_keys();
    assert!(
        used.len() > 90,
        "Suche findet zu wenige Schlüssel: {}",
        used.len()
    );
    assert!(used.contains("tab.library") && used.contains("fail.busy_title"));
    let missing: Vec<_> = used.into_iter().filter(|k| !de.contains(k)).collect();
    assert!(missing.is_empty(), "fehlende Schlüssel: {missing:?}");
}

#[test]
fn placeholders_are_replaced_and_language_switches() {
    i18n::set(Lang::En);
    assert_eq!(i18n::tf("toast.shown", &[("display", "X")]), "Shown on X");
    i18n::set(Lang::De);
    assert_eq!(
        i18n::tf("toast.shown", &[("display", "X")]),
        "Gezeigt auf X"
    );
    assert_eq!(i18n::t("gibt.es.nicht"), "gibt.es.nicht");
}
