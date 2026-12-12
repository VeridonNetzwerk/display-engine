// SPDX-License-Identifier: GPL-3.0-or-later
//! Übersetzungen: `lang/<code>.json` (Schlüssel → Text), Deutsch ist die Quelle.
//! Platzhalter im Text: `{name}`, ersetzt mit [`tf`].
//!
//! Fehlt ein Schlüssel in der gewählten Sprache, kommt Englisch, danach Deutsch, sonst der
//! Schlüssel selbst. Sprachen, deren Datei noch kaum übersetzt ist, stehen nicht zur Auswahl
//! (siehe [`available`]).

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Sprache der Oberfläche; dieselbe Liste wie in den Einstellungen.
pub use de_core::settings::Language as Lang;

pub const DE_JSON: &str = include_str!("../lang/de.json");
pub const EN_JSON: &str = include_str!("../lang/en.json");

/// (Sprache, Dateiname ohne Endung, Name in der eigenen Sprache, Inhalt der Datei)
pub const LANGS: [(Lang, &str, &str, &str); 14] = [
    (Lang::De, "de", "Deutsch", DE_JSON),
    (Lang::En, "en", "English", EN_JSON),
    (Lang::Es, "es", "Español", include_str!("../lang/es.json")),
    (Lang::Fr, "fr", "Français", include_str!("../lang/fr.json")),
    (Lang::It, "it", "Italiano", include_str!("../lang/it.json")),
    (Lang::Ja, "ja", "日本語", include_str!("../lang/ja.json")),
    (Lang::Ko, "ko", "한국어", include_str!("../lang/ko.json")),
    (
        Lang::Nl,
        "nl",
        "Nederlands",
        include_str!("../lang/nl.json"),
    ),
    (Lang::Pl, "pl", "Polski", include_str!("../lang/pl.json")),
    (
        Lang::PtBr,
        "pt-BR",
        "Português (Brasil)",
        include_str!("../lang/pt-BR.json"),
    ),
    (Lang::Ru, "ru", "Русский", include_str!("../lang/ru.json")),
    (Lang::Tr, "tr", "Türkçe", include_str!("../lang/tr.json")),
    (
        Lang::ZhCn,
        "zh-CN",
        "简体中文",
        include_str!("../lang/zh-CN.json"),
    ),
    (
        Lang::ZhTw,
        "zh-TW",
        "繁體中文",
        include_str!("../lang/zh-TW.json"),
    ),
];

/// Ab diesem Anteil übersetzter Schlüssel erscheint eine Sprache in der Auswahl.
pub const MIN_COVERAGE: f32 = 0.9;

static CURRENT: AtomicU8 = AtomicU8::new(0);

fn tables() -> &'static Vec<HashMap<String, String>> {
    static T: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();
    T.get_or_init(|| {
        LANGS
            .iter()
            .map(|(_, code, _, json)| {
                // Eine kaputte Übersetzung darf das Programm nicht aufhalten: dann eben leer.
                serde_json::from_str::<HashMap<String, String>>(json)
                    .map(|mut m| {
                        m.retain(|k, v| !k.starts_with('_') && !v.trim().is_empty());
                        m
                    })
                    .unwrap_or_else(|e| {
                        eprintln!("lang/{code}.json ist kein gültiges JSON: {e}");
                        HashMap::new()
                    })
            })
            .collect()
    })
}

pub fn set(lang: Lang) {
    CURRENT.store(lang.index() as u8, Ordering::Relaxed);
    de_theme::clock::set_names(calendar());
}

pub fn current() -> Lang {
    Lang::from_index(CURRENT.load(Ordering::Relaxed) as usize)
}

/// Anteil der deutschen Schlüssel, die in `lang` übersetzt sind (0–1).
pub fn coverage(lang: Lang) -> f32 {
    let tb = tables();
    let de = &tb[0];
    if de.is_empty() {
        return 0.0;
    }
    let have = tb[lang.index()]
        .keys()
        .filter(|k| de.contains_key(*k))
        .count();
    have as f32 / de.len() as f32
}

/// Sprachen für die Auswahl: Deutsch, Englisch und alle ausreichend übersetzten. Die gerade
/// gewählte steht immer dabei.
pub fn available() -> Vec<Lang> {
    let cur = current();
    LANGS
        .iter()
        .map(|l| l.0)
        .filter(|l| matches!(l, Lang::De | Lang::En) || *l == cur || coverage(*l) >= MIN_COVERAGE)
        .collect()
}

/// Dateicode der aktuellen Sprache („de“, „pt-BR“).
pub fn code() -> &'static str {
    LANGS[current().index()].1
}

/// Name der Sprache in ihrer eigenen Sprache („Français“).
pub fn native_name(lang: Lang) -> &'static str {
    LANGS[lang.index()].2
}

/// Text zum Schlüssel in der aktuellen Sprache. Fehlt er, kommt Englisch, dann Deutsch,
/// sonst der Schlüssel.
pub fn t(key: &str) -> String {
    lookup(key).unwrap_or_else(|| key.to_string())
}

/// Wie [`t`], aber `None`, wenn es den Schlüssel in keiner Sprache gibt.
pub fn lookup(key: &str) -> Option<String> {
    let tb = tables();
    let cur = current().index();
    tb[cur]
        .get(key)
        .or_else(|| if cur == 0 { None } else { tb[1].get(key) })
        .or_else(|| tb[0].get(key))
        .cloned()
}

/// Wie [`t`], ersetzt `{name}` durch Werte.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    let mut s = t(key);
    for (k, v) in args {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// Anzeigename eines Sensors: `sensor.<id>` aus der Sprachdatei, sonst der eingebaute Name
/// (Deutsch oder Englisch).
pub fn sensor_label(id: &str) -> String {
    if let Some(s) = lookup(&format!("sensor.{id}")) {
        return s;
    }
    let (de, en) = de_sensors::labels(id);
    if current() == Lang::De { de } else { en }
}

/// Monats- und Tagesnamen und Datumsmuster für Uhr-Ebenen aus der Sprachdatei.
/// `None`, wenn etwas fehlt oder nicht passt (dann gelten die eingebauten Namen).
fn calendar() -> Option<de_theme::clock::Names> {
    let list = |k: &str, n: usize| -> Option<Vec<String>> {
        let v: Vec<String> = lookup(k)?
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        (v.len() == n && v.iter().all(|s| !s.is_empty())).then_some(v)
    };
    Some(de_theme::clock::Names {
        days: list("clock.days", 7)?.try_into().ok()?,
        days_short: list("clock.days_short", 7)?.try_into().ok()?,
        months: list("clock.months", 12)?.try_into().ok()?,
        date_short: lookup("clock.date_short")?,
        date_long: lookup("clock.date_long")?,
    })
}
