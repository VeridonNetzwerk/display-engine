// SPDX-License-Identifier: GPL-3.0-or-later
//! Hinweis auf eine neue Version. Beim Start (einmal je Programmlauf, abschaltbar) fragt
//! Display Engine die neueste Veröffentlichung auf GitHub ab. Heruntergeladen oder installiert
//! wird nichts: Der Hinweis öffnet nur die Seite der Veröffentlichung im Browser.

use super::*;
use crate::St;
use serde_json::Value;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const LATEST: &str = "https://api.github.com/repos/VeridonNetzwerk/display-engine/releases/latest";
/// Nur Seiten unter dieser Adresse werden geöffnet.
const PAGE_PREFIX: &str = "https://github.com/VeridonNetzwerk/display-engine/releases/";

#[derive(Debug, Clone, PartialEq)]
struct Release {
    version: String,
    url: String,
    notes: String,
}

static CHECKED: AtomicBool = AtomicBool::new(false);
static FOUND: Mutex<Option<Release>> = Mutex::new(None);

/// „v1.2.3“, „1.2“ → [1, 2, 3] / [1, 2, 0]. Vorabversionen („1.2.0-beta“) und Unlesbares: `None`.
fn parse_version(s: &str) -> Option<[u64; 3]> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    if s.contains('-') || s.is_empty() {
        return None;
    }
    let mut out = [0u64; 3];
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        out[i] = p.parse().ok()?;
    }
    Some(out)
}

/// Antwort von `releases/latest` → Veröffentlichung, wenn sie neuer als `current` ist.
fn newer_release(v: &Value, current: &str) -> Option<Release> {
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let new = parse_version(tag)?;
    if new <= parse_version(current)? {
        return None;
    }
    let url = v["html_url"]
        .as_str()
        .filter(|u| u.starts_with(PAGE_PREFIX))?;
    let notes: String = v["body"]
        .as_str()
        .unwrap_or("")
        .replace("\r\n", "\n")
        .chars()
        .take(3000)
        .collect();
    Some(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        url: url.to_string(),
        notes: notes.trim().to_string(),
    })
}

fn fetch() -> Result<Option<Release>, String> {
    let (status, body) = de_ui::store::request(
        "GET",
        LATEST,
        &[("Accept", "application/vnd.github+json")],
        None,
        512 * 1024,
    )?;
    // 404: noch keine Veröffentlichung.
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(format!("GitHub antwortet mit {status}"));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    Ok(newer_release(&v, env!("CARGO_PKG_VERSION")))
}

impl App {
    /// Einmal je Programmlauf im Hintergrund nachsehen (wenn eingeschaltet).
    pub(super) fn update_check(&mut self) {
        self.push_update();
        if !self.settings.check_updates || CHECKED.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(|| {
            // Fehler (offline, GitHub-Limit) bleiben still: Es gibt dann einfach keinen Hinweis.
            if let Ok(found) = fetch() {
                post(move |a| a.update_result(Ok(found)));
            }
        });
    }

    /// „Jetzt suchen“ unter „Über“.
    fn update_check_now(&mut self) {
        let Some(w) = &self.window else { return };
        w.global::<St>().set_update_state(1);
        std::thread::spawn(|| {
            let r = fetch();
            post(move |a| a.update_result(r));
        });
    }

    fn update_result(&mut self, result: Result<Option<Release>, String>) {
        let state = match result {
            Ok(Some(r)) => {
                *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                3
            }
            Ok(None) => 2,
            Err(_) => 4,
        };
        if let Some(w) = &self.window {
            let g = w.global::<St>();
            g.set_update_state(state);
            if let Some(r) = FOUND.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                g.set_update_found(r.version.clone().into());
                g.set_update_news(r.notes.clone().into());
            }
        }
        self.push_update();
    }

    /// Hinweis zeigen, wenn eine neue Version bekannt und nicht übersprungen ist.
    fn push_update(&mut self) {
        let Some(w) = &self.window else { return };
        w.global::<St>()
            .set_check_updates(self.settings.check_updates);
        let found = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match found
            .filter(|r| r.version != self.settings.skipped_update && self.settings.check_updates)
        {
            Some(r) => {
                w.set_update_version(r.version.into());
                w.set_update_notes(r.notes.into());
            }
            None => {
                w.set_update_version(SharedString::new());
                w.set_update_notes(SharedString::new());
            }
        }
    }

    fn update_open(&mut self) {
        let found = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(r) = found.filter(|r| r.url.starts_with(PAGE_PREFIX)) {
            help::open_external(&r.url);
        }
    }

    fn update_skip(&mut self) {
        let found = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(r) = found {
            self.settings.skipped_update = r.version;
            self.schedule_save();
        }
        self.push_update();
    }

    fn check_updates_changed(&mut self, on: bool) {
        self.settings.check_updates = on;
        self.schedule_save();
        if on {
            self.update_check();
        } else {
            self.push_update();
        }
    }
}

pub(super) fn wire(w: &AppWindow) {
    w.on_update_open(|| {
        with_app(|a| a.update_open());
    });
    w.on_update_skip(|| {
        with_app(|a| a.update_skip());
    });
    w.global::<St>().on_update_check_now(|| {
        with_app(|a| a.update_check_now());
    });
    w.global::<St>().on_update_download(|| {
        with_app(|a| a.update_open());
    });
    w.global::<St>().on_check_updates_changed(|v| {
        with_app(|a| a.check_updates_changed(v));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, url: &str) -> Value {
        serde_json::json!({ "tag_name": tag, "html_url": url, "body": "Neu:\r\n- A", "draft": false, "prerelease": false })
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v0.10.0"), Some([0, 10, 0]));
        assert_eq!(parse_version("1.2"), Some([1, 2, 0]));
        assert_eq!(parse_version("1.2.0-beta"), None);
        assert_eq!(parse_version("x"), None);
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    }

    #[test]
    fn only_newer_releases_on_the_project_page() {
        let page = format!("{PAGE_PREFIX}tag/v0.2.0");
        let r = newer_release(&rel("v0.2.0", &page), "0.1.0").unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.notes, "Neu:\n- A");
        assert!(newer_release(&rel("v0.1.0", &page), "0.1.0").is_none());
        assert!(newer_release(&rel("v0.0.9", &page), "0.1.0").is_none());
        assert!(newer_release(&rel("v9.0.0", "https://example.org/x"), "0.1.0").is_none());
        let mut pre = rel("v0.3.0", &page);
        pre["prerelease"] = true.into();
        assert!(newer_release(&pre, "0.1.0").is_none());
    }
}
