// SPDX-License-Identifier: GPL-3.0-or-later
//! „Entdecken“: Themes aus einem öffentlichen GitHub-Repository.
//!
//! Die Liste ist eine Datei `index.json` (Format in `docs/formats/store.md`). Geladen wird nur,
//! wenn der Nutzer „Entdecken“ öffnet oder etwas herunterlädt, nur über HTTPS und nur von der
//! festen Adresse unten. Jede Datei hat eine Größengrenze; Themes werden mit SHA-256 geprüft und
//! wie jede andere `.detheme`-Datei vor dem Hinzufügen geprüft. Geld spielt keine Rolle.

use serde::Deserialize;

/// Adresse der Liste. Beim Bauen überschreibbar mit `DE_STORE_URL=https://…/index.json`.
pub const INDEX_URL: &str = match option_env!("DE_STORE_URL") {
    Some(u) => u,
    None => {
        "https://raw.githubusercontent.com/VeridonNetzwerk/display-engine-themes/main/index.json"
    }
};

/// Seite des Repositorys (zum Hochladen eigener Themes).
pub const REPO_PAGE: &str = match option_env!("DE_STORE_PAGE") {
    Some(u) => u,
    None => "https://github.com/VeridonNetzwerk/display-engine-themes",
};

/// Server, der eigene Themes annimmt (`server/` im Theme-Repository). Beim Bauen änderbar mit
/// `DE_SHARE_URL=https://…`.
pub const SHARE_URL: &str = match option_env!("DE_SHARE_URL") {
    Some(u) => u,
    None => "https://themes.tabemono.me",
};

/// Adresse des Freigabe-Servers. Debug-Builds nehmen zum Testen `DE_SHARE_TEST_URL`.
pub fn share_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("DE_SHARE_TEST_URL") {
        return u;
    }
    SHARE_URL.to_string()
}

pub const MAX_INDEX: usize = 2 * 1024 * 1024;
pub const MAX_PREVIEW: usize = 3 * 1024 * 1024;
pub const MAX_THEME: usize = 64 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 2000;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Index {
    pub format: u32,
    #[serde(default)]
    pub themes: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    /// Katalog-Kennung des Displays, für das es gemacht ist (leer: beliebig).
    pub display: String,
    pub width: u32,
    pub height: u32,
    pub tags: Vec<String>,
    /// Pfad der `.detheme`-Datei, relativ zur Liste.
    pub file: String,
    /// Vorschaubild (PNG/JPEG), relativ zur Liste.
    pub preview: String,
    pub size: u64,
    pub sha256: String,
    pub license: String,
    pub added: String,
    /// Umgewandelt aus einem fremden Format (leer: eigenes Theme) und dessen Urheber.
    pub ported_from: String,
    pub original_author: String,
    /// Kategorie (siehe [`CATEGORIES`]); fehlt sie oder ist sie unbekannt, wird sie aus den
    /// Stichwörtern abgeleitet.
    pub category: String,
    /// Antworten aus dem Fragebogen beim Teilen (siehe [`QUESTIONS`], [`COLORS`]), z. B.
    /// `{"anime": "Naruto", "color": "red"}`. Unbekannte Schlüssel fallen weg.
    pub details: std::collections::BTreeMap<String, String>,
}

/// Fragebogen beim Teilen: je Kategorie die Fragen (Schlüssel), alle freiwillig. Die erste Frage
/// ist der Unterfilter in „Entdecken“ (z. B. welcher Anime). Dazu kommt bei allen `color`.
pub const QUESTIONS: &[(&str, &[&str])] = &[
    ("gaming", &["game", "character"]),
    ("anime", &["anime", "character"]),
    ("scifi", &["franchise", "character"]),
    ("monitor", &["hardware"]),
    ("minimal", &["style"]),
    ("nature", &["motif"]),
    ("vehicles", &["brand", "model"]),
    ("abstract", &["style"]),
    ("other", &["subject"]),
];

/// Hauptfarben für den Fragebogen (Schlüssel `color`).
pub const COLORS: &[(&str, u32)] = &[
    ("black", 0x1e1f22),
    ("white", 0xf2f3f5),
    ("red", 0xe5484d),
    ("orange", 0xf08c2e),
    ("yellow", 0xf5d90a),
    ("green", 0x30a46c),
    ("cyan", 0x05a2c2),
    ("blue", 0x3e63dd),
    ("purple", 0x8e4ec6),
    ("pink", 0xd6409f),
    ("colorful", 0),
];

/// Fragen zu einer Kategorie.
pub fn questions(category: &str) -> &'static [&'static str] {
    QUESTIONS
        .iter()
        .find(|(c, _)| *c == category)
        .map_or(&[], |(_, q)| q)
}

/// Gültiger Antwort-Schlüssel (irgendeine Frage oder `color`).
pub fn known_detail(key: &str) -> bool {
    key == "color" || QUESTIONS.iter().any(|(_, q)| q.contains(&key))
}

/// Antworten bereinigen: nur bekannte Schlüssel, Farbe nur aus [`COLORS`], höchstens 60 Zeichen,
/// leere fallen weg.
pub fn clean_details(
    d: std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    d.into_iter()
        .filter(|(k, _)| known_detail(k))
        .map(|(k, v)| {
            let v = clip(v.trim(), 60);
            (k, v)
        })
        .filter(|(k, v)| !v.is_empty() && (k != "color" || COLORS.iter().any(|c| c.0 == v)))
        .take(8)
        .collect()
}

/// Feste Kategorien für „Entdecken“ (Kennung, Stichwörter zum Ableiten). Reihenfolge wie in der
/// Seitenleiste; `other` fängt alles Übrige.
pub const CATEGORIES: &[(&str, &[&str])] = &[
    (
        "gaming",
        &[
            "game",
            "gaming",
            "spiel",
            "apex",
            "call of duty",
            "cod",
            "valorant",
            "fortnite",
            "minecraft",
            "league",
            "counter",
            "cs2",
            "elden",
            "gta",
            "overwatch",
            "darius",
            "metroid",
            "kirby",
            "assassin",
        ],
    ),
    (
        "anime",
        &["anime", "manga", "waifu", "chibi", "gundam", "dragon ball"],
    ),
    (
        "scifi",
        &[
            "cyberpunk",
            "sci-fi",
            "scifi",
            "science fiction",
            "neon",
            "space",
            "weltraum",
            "futur",
        ],
    ),
    (
        "monitor",
        &[
            "monitor",
            "system",
            "hardware",
            "sensor",
            "dashboard",
            "cpu",
            "gpu",
            "stats",
        ],
    ),
    (
        "minimal",
        &["minimal", "clean", "simple", "schlicht", "einfach"],
    ),
    (
        "nature",
        &[
            "natur",
            "nature",
            "landscape",
            "landschaft",
            "forest",
            "wald",
            "ocean",
            "meer",
        ],
    ),
    (
        "vehicles",
        &[
            "car", "cars", "auto", "fahrzeug", "racing", "motorrad", "bike",
        ],
    ),
    (
        "abstract",
        &[
            "abstract", "abstrakt", "gradient", "verlauf", "pattern", "muster",
        ],
    ),
    ("other", &[]),
];

/// Kategorie eines Eintrags: die angegebene, wenn bekannt, sonst aus Stichwörtern und Titel
/// abgeleitet, sonst `other`.
pub fn category_of(category: &str, tags: &[String], title: &str) -> &'static str {
    if let Some((k, _)) = CATEGORIES.iter().find(|(k, _)| *k == category) {
        return k;
    }
    let words: Vec<String> = tags
        .iter()
        .map(|t| t.to_lowercase())
        .chain(std::iter::once(title.to_lowercase()))
        .collect();
    CATEGORIES
        .iter()
        .find(|(_, keys)| keys.iter().any(|k| words.iter().any(|w| w.contains(k))))
        .map_or("other", |(k, _)| k)
}

/// Größenklasse einer Auflösung: (kurze Seite, lange Seite). Hoch- und Querformat zählen
/// gleich, weil Themes gedreht werden. `None`, wenn keine Größe bekannt ist.
pub fn size_class(w: u32, h: u32) -> Option<(u32, u32)> {
    (w > 0 && h > 0).then(|| (w.min(h), w.max(h)))
}

/// Zollangabe in einem Modellnamen (`Smart Screen 8,8" (Rev. C)` → `8,8`), so wie sie dort
/// steht: die Zahl direkt vor dem ersten Zollzeichen.
pub fn inch_of(name: &str) -> Option<&str> {
    let end = name.find(['"', '″'])?;
    let head = &name[..end];
    let start = head
        .rfind(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .map_or(0, |i| i + 1);
    let num = head[start..].trim_matches([',', '.']);
    num.starts_with(|c: char| c.is_ascii_digit()).then_some(num)
}

/// Zollzahl zum Sortieren.
pub fn inch_value(s: &str) -> f32 {
    s.replace(',', ".").parse().unwrap_or(0.0)
}

/// Liste lesen und unbrauchbare Einträge verwerfen.
pub fn parse_index(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let idx: Index = serde_json::from_slice(bytes).map_err(|e| format!("Liste unlesbar: {e}"))?;
    if idx.format != 1 {
        return Err(format!(
            "Listenformat {} wird nicht unterstützt",
            idx.format
        ));
    }
    let mut seen = std::collections::HashSet::new();
    Ok(idx
        .themes
        .into_iter()
        .filter(|e| valid_id(&e.id) && seen.insert(e.id.clone()))
        .filter(|e| safe_rel(&e.file) && e.file.to_ascii_lowercase().ends_with(".detheme"))
        .filter(|e| e.preview.is_empty() || safe_rel(&e.preview))
        .filter(|e| e.sha256.len() == 64 && e.sha256.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|mut e| {
            e.title = clip(&e.title, 80);
            e.author = clip(&e.author, 60);
            e.description = clip(&e.description, 1000);
            e.license = clip(&e.license, 60);
            e.ported_from = clip(&e.ported_from, 100);
            e.original_author = clip(&e.original_author, 100);
            e.tags.truncate(12);
            e.tags.iter_mut().for_each(|t| *t = clip(t, 30));
            e.category = category_of(&e.category, &e.tags, &e.title).to_string();
            e.details = clean_details(std::mem::take(&mut e.details));
            e
        })
        .take(MAX_ENTRIES)
        .collect())
}

fn clip(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// Relativer Pfad ohne Ausbruch (kein `..`, kein `/` am Anfang, keine Rückstriche).
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 200
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && !p.contains('?')
        && !p.contains('#')
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// Adresse einer Datei neben der Liste.
pub fn url_of(rel: &str) -> String {
    let base = INDEX_URL.rsplit_once('/').map_or(INDEX_URL, |(b, _)| b);
    let enc: String = rel
        .chars()
        .map(|c| match c {
            ' ' => "%20".to_string(),
            c => c.to_string(),
        })
        .collect();
    format!("{base}/{enc}")
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 (Windows CNG).
#[cfg(windows)]
pub fn sha256(data: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0u8; 32];
    // SAFETY: Ein- und Ausgabe sind gültige Puffer; der Pseudo-Handle braucht kein Öffnen.
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    (st.0 == 0).then(|| hex(&out))
}

#[cfg(not(windows))]
pub fn sha256(_data: &[u8]) -> Option<String> {
    None
}

/// Datei per HTTPS laden (höchstens `max` Bytes). Nur Antwort 200 gilt als Erfolg.
pub fn get(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let (status, body) = request("GET", url, &[], None, max)?;
    if status != 200 {
        return Err(format!("Server antwortet mit {status}"));
    }
    Ok(body)
}

/// HTTPS-Anfrage mit Kopfzeilen und optionalem Inhalt. Gibt Status und Antwort zurück
/// (höchstens `max` Bytes). Nur `https://`.
#[cfg(windows)]
pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    max: usize,
) -> Result<(u16, Vec<u8>), String> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::PCWSTR;

    // Nur in Debug-Builds: lokaler Test-Server ohne TLS (http://127.0.0.1:<port>/…).
    let (host, path, secure, port) = if let Some(rest) = url.strip_prefix("https://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        (host, path, true, INTERNET_DEFAULT_HTTPS_PORT)
    } else if let Some(rest) = url
        .strip_prefix("http://127.0.0.1:")
        .filter(|_| cfg!(debug_assertions))
    {
        let (p, path) = rest.split_once('/').unwrap_or((rest, ""));
        let port = p
            .parse::<u16>()
            .map_err(|_| "ungültige Adresse".to_string())?;
        ("127.0.0.1", path, false, port)
    } else {
        return Err("nur HTTPS-Adressen".into());
    };
    if host.is_empty() || host.contains(['@', ':']) {
        return Err("ungültige Adresse".into());
    }
    if headers
        .iter()
        .any(|(k, v)| k.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']))
    {
        return Err("ungültige Kopfzeile".into());
    }
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let (agent, whost, wpath, wmethod) = (
        w(concat!("DisplayEngine/", env!("CARGO_PKG_VERSION"))),
        w(host),
        w(&format!("/{path}")),
        w(method),
    );
    let head: String = headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}\r\n"))
        .collect();
    let whead: Vec<u16> = head.encode_utf16().collect();
    struct H(*mut core::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Handle stammt von WinHTTP und wird genau einmal geschlossen.
                let _ = unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    // SAFETY: Alle Zeichenketten und Puffer leben bis zum Ende der Funktion; Handles werden
    // über `H` geschlossen.
    unsafe {
        let s = H(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if s.0.is_null() {
            return Err("Internetzugang nicht verfügbar".into());
        }
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 60_000, 60_000);
        let c = H(WinHttpConnect(s.0, PCWSTR(whost.as_ptr()), port, 0));
        if c.0.is_null() {
            return Err("Server nicht erreichbar".into());
        }
        let r = H(WinHttpOpenRequest(
            c.0,
            PCWSTR(wmethod.as_ptr()),
            PCWSTR(wpath.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        ));
        if r.0.is_null() {
            return Err("Anfrage nicht möglich".into());
        }
        let total = body.map_or(0, |b| b.len()) as u32;
        WinHttpSendRequest(
            r.0,
            (!whead.is_empty()).then_some(whead.as_slice()),
            None,
            0,
            total,
            0,
        )
        .map_err(|e| e.message())?;
        // Inhalt in Stücken senden, damit große Uploads nicht an einer Zeitgrenze scheitern.
        if let Some(b) = body {
            for chunk in b.chunks(256 * 1024) {
                let mut sent = 0u32;
                WinHttpWriteData(
                    r.0,
                    Some(chunk.as_ptr() as *const _),
                    chunk.len() as u32,
                    &mut sent,
                )
                .map_err(|e| e.message())?;
            }
        }
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|e| e.message())?;
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.message())?;
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0u32;
            WinHttpReadData(r.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n)
                .map_err(|e| e.message())?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max {
                return Err("Antwort ist zu groß".into());
            }
        }
        Ok((status as u16, out))
    }
}

#[cfg(not(windows))]
pub fn request(
    _method: &str,
    _url: &str,
    _headers: &[(&str, &str)],
    _body: Option<&[u8]>,
    _max: usize,
) -> Result<(u16, Vec<u8>), String> {
    Err("nur unter Windows".into())
}

/// Für Formulare und Kopfzeilen: alles außer A–Z, a–z, 0–9 und `-_.~` als %XX (UTF-8).
pub fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_from_field_or_tags() {
        let tags = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(category_of("anime", &tags(&["cpu"]), "x"), "anime");
        assert_eq!(category_of("", &tags(&["Cyberpunk", "neon"]), "x"), "scifi");
        assert_eq!(category_of("quatsch", &[], "Apex Legends"), "gaming");
        assert_eq!(category_of("", &[], "Irgendwas"), "other");
    }

    #[test]
    fn details_are_cleaned() {
        let d: std::collections::BTreeMap<String, String> = [
            ("anime", " Naruto "),
            ("color", "red"),
            ("evil", "x"),
            ("game", ""),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let c = clean_details(d);
        assert_eq!(c.len(), 2);
        assert_eq!(c["anime"], "Naruto");
        assert_eq!(c["color"], "red");
        let bad = [("color".to_string(), "lila-blassblau".to_string())].into();
        assert!(clean_details(bad).is_empty());
        assert_eq!(questions("anime")[0], "anime");
        assert!(questions("quatsch").is_empty());
    }

    #[test]
    fn size_classes_ignore_rotation() {
        assert_eq!(size_class(480, 1920), Some((480, 1920)));
        assert_eq!(size_class(1920, 480), Some((480, 1920)));
        assert_eq!(size_class(0, 480), None);
    }

    #[test]
    fn inches_from_model_names() {
        assert_eq!(inch_of("8,8\" USB"), Some("8,8"));
        assert_eq!(inch_of("12,68\" USB"), Some("12,68"));
        assert_eq!(inch_of("3.5\" Rev. A"), Some("3.5"));
        assert_eq!(inch_of("Smart Screen 8,8\" (Rev. C)"), Some("8,8"));
        assert_eq!(inch_of("Display FS 0,96\""), Some("0,96"));
        assert_eq!(inch_of("GrandVision 480"), None);
        assert_eq!(inch_of("480x320"), None);
        assert!(inch_value("9,2") > inch_value("8,8"));
    }

    #[test]
    fn index_rejects_unsafe_entries() {
        let sha = "a".repeat(64);
        let json = format!(
            r#"{{"format":1,"themes":[
            {{"id":"ok","title":"Gut","file":"themes/ok.detheme","sha256":"{sha}"}},
            {{"id":"ok","title":"Doppelt","file":"themes/ok2.detheme","sha256":"{sha}"}},
            {{"id":"weg","file":"../x.detheme","sha256":"{sha}"}},
            {{"id":"exe","file":"a.exe","sha256":"{sha}"}},
            {{"id":"bad id","file":"b.detheme","sha256":"{sha}"}},
            {{"id":"nosha","file":"c.detheme","sha256":"x"}},
            {{"id":"abs","file":"/etc/c.detheme","sha256":"{sha}"}}
        ]}}"#
        );
        let v = parse_index(json.as_bytes()).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Gut");
        assert!(parse_index(br#"{"format":2,"themes":[]}"#).is_err());
        assert!(url_of("themes/a b.detheme").ends_with("/themes/a%20b.detheme"));
        assert!(url_of("x.png").starts_with("https://"));
        assert_eq!(pct("Uhr & Grün"), "Uhr%20%26%20Gr%C3%BCn");
        assert!(SHARE_URL.starts_with("https://"));
    }

    #[cfg(windows)]
    #[test]
    fn sha256_matches_known_value() {
        assert_eq!(
            sha256(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
