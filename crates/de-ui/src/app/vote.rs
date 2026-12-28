// SPDX-License-Identifier: GPL-3.0-or-later
//! Likes and dislikes in "Discover". The numbers are stored on the sharing server
//! (`store::SHARE_URL`), not in the theme list. Voting requires a GitHub login (one vote per
//! account and theme); viewing is open to everyone.

use super::share::server_message;
use super::*;
use crate::Dc;
use de_ui::store;
use serde_json::Value;

/// Response from `GET /api/votes`: numbers per theme, own votes, whether the login is valid.
struct Loaded {
    votes: HashMap<String, (u32, u32)>,
    /// last 30 days (missing on older servers)
    trend: HashMap<String, (u32, u32)>,
    mine: HashMap<String, i32>,
    /// anonymous numbers: identifier → (downloads, favorites); missing on older servers
    stats: Counts,
    signed_in: bool,
}

/// `[Likes, Dislikes, …]` starting at index `at` (0: all, 2: last 30 days).
fn counts(v: &Value, at: usize) -> Option<(u32, u32)> {
    let up = v.get(at)?.as_u64()?.min(u32::MAX as u64) as u32;
    let down = v.get(at + 1)?.as_u64()?.min(u32::MAX as u64) as u32;
    Some((up, down))
}

type Counts = HashMap<String, (u32, u32)>;

fn parse(v: &Value) -> (Counts, Counts, HashMap<String, i32>) {
    let pick = |at: usize| -> Counts {
        v["votes"]
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| store::valid_id(k))
                    .filter_map(|(k, x)| Some((k.clone(), counts(x, at)?)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (votes, trend) = (pick(0), pick(2));
    let mine = v["mine"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, x)| Some((k.clone(), x.as_i64()?.clamp(-1, 1) as i32)))
                .filter(|(_, x)| *x != 0)
                .collect()
        })
        .unwrap_or_default();
    (votes, trend, mine)
}

/// `"stats": {"id": [Downloads, Favorites]}`.
fn parse_stats(v: &Value) -> Counts {
    v["stats"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, _)| store::valid_id(k))
                .filter_map(|(k, x)| Some((k.clone(), counts(x, 0)?)))
                .collect()
        })
        .unwrap_or_default()
}

fn fetch(token: Option<String>) -> Result<Loaded, String> {
    let auth = token.as_ref().map(|t| format!("Bearer {t}"));
    let headers: Vec<(&str, &str)> = auth
        .as_deref()
        .map(|a| vec![("Authorization", a)])
        .unwrap_or_default();
    let url = format!("{}/api/votes", store::share_url());
    let (status, body) = store::request("GET", &url, &headers, None, 2 * 1024 * 1024)?;
    if status == 401 && token.is_some() {
        // Login expired: still show the numbers.
        let mut r = fetch(None)?;
        r.signed_in = false;
        return Ok(r);
    }
    if status != 200 {
        return Err(server_message(&body, status));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let (votes, trend, mine) = parse(&v);
    Ok(Loaded {
        votes,
        trend,
        mine,
        stats: parse_stats(&v),
        // `github_down`: The server could not query GitHub – stay logged in.
        signed_in: token.is_some()
            && (v["login"].is_string() || v["github_down"].as_bool() == Some(true)),
    })
}

impl App {
    /// Reload numbers (and own votes, if logged in).
    pub(super) fn votes_reload(&mut self) {
        let token = self.auth_token();
        self.discover.signed_in = token.is_some();
        if token.is_none() {
            self.discover.my_votes.clear();
        }
        self.push_discover();
        std::thread::spawn(move || {
            let r = fetch(token);
            post(move |a| a.votes_loaded(r));
        });
    }

    fn votes_loaded(&mut self, r: Result<Loaded, String>) {
        // Server unreachable: list stays without numbers, downloading still works.
        if let Ok(l) = r {
            self.discover.votes = l.votes;
            self.discover.trend = l.trend;
            self.discover.my_votes = l.mine;
            self.discover.stats = l.stats;
            self.discover.signed_in = l.signed_in;
            self.push_discover();
        }
    }

    /// Like (1) or dislike (-1); casting the same vote again takes it back.
    pub(super) fn vote(&mut self, id: String, v: i32) {
        let Some(token) = self.auth_token() else {
            self.vote_login();
            return;
        };
        if !store::valid_id(&id) || !(v == 1 || v == -1) {
            return;
        }
        let old = self.discover.my_votes.get(&id).copied().unwrap_or(0);
        let new = if old == v { 0 } else { v };
        // Show immediately, the server confirms the real numbers.
        let c = self.discover.votes.entry(id.clone()).or_insert((0, 0));
        match old {
            1 => c.0 = c.0.saturating_sub(1),
            -1 => c.1 = c.1.saturating_sub(1),
            _ => {}
        }
        match new {
            1 => c.0 += 1,
            -1 => c.1 += 1,
            _ => {}
        }
        if new == 0 {
            self.discover.my_votes.remove(&id);
        } else {
            self.discover.my_votes.insert(id.clone(), new);
        }
        self.push_discover();
        std::thread::spawn(move || {
            let r = (|| -> Result<Value, String> {
                let auth = format!("Bearer {token}");
                let body = serde_json::json!({ "theme": id, "vote": new }).to_string();
                let (status, out) = store::request(
                    "POST",
                    &format!("{}/api/votes", store::share_url()),
                    &[
                        ("Authorization", &auth),
                        ("Content-Type", "application/json"),
                    ],
                    Some(body.as_bytes()),
                    64 * 1024,
                )?;
                if status != 200 {
                    return Err(server_message(&out, status));
                }
                serde_json::from_slice(&out).map_err(|e| e.to_string())
            })();
            post(move |a| a.vote_done(id, r));
        });
    }

    fn vote_done(&mut self, id: String, r: Result<Value, String>) {
        match r {
            Ok(v) => {
                if let (Some(up), Some(down)) = (v["up"].as_u64(), v["down"].as_u64()) {
                    self.discover
                        .votes
                        .insert(id.clone(), (up as u32, down as u32));
                }
                match v["mine"].as_i64().unwrap_or(0).clamp(-1, 1) as i32 {
                    0 => self.discover.my_votes.remove(&id),
                    m => self.discover.my_votes.insert(id, m),
                };
                self.push_discover();
            }
            Err(e) => {
                self.show_toast(tf("vt.err", &[("0", &e)]));
                self.votes_reload();
            }
        }
    }
}

/// Reasons for "Report theme", in the order of the dialog (same keys as the server).
pub(super) const REPORT_REASONS: [&str; 5] = ["copyright", "offensive", "broken", "spam", "other"];

/// Report as JSON for `POST /api/reports`; `None` for an invalid reason or missing text for
/// "Something else".
fn report_body(id: &str, reason: usize, text: &str) -> Option<String> {
    let key = REPORT_REASONS.get(reason)?;
    let text: String = text.trim().chars().take(500).collect();
    if !store::valid_id(id) || (*key == "other" && text.is_empty()) {
        return None;
    }
    Some(serde_json::json!({ "theme": id, "reason": key, "text": text }).to_string())
}

impl App {
    /// Report theme. Login is optional; logged-in users send it along.
    pub(super) fn report(&mut self, id: String, reason: i32, text: String) {
        let Some(body) = report_body(&id, reason.max(0) as usize, &text).filter(|_| reason >= 0)
        else {
            return;
        };
        let token = self.auth_token();
        if let Some(w) = &self.window {
            w.global::<Dc>().set_report_busy(true);
        }
        std::thread::spawn(move || {
            let r = (|| -> Result<(), String> {
                let auth = token.map(|t| format!("Bearer {t}"));
                let mut headers = vec![("Content-Type", "application/json")];
                if let Some(a) = auth.as_deref() {
                    headers.push(("Authorization", a));
                }
                let (status, out) = store::request(
                    "POST",
                    &format!("{}/api/reports", store::share_url()),
                    &headers,
                    Some(body.as_bytes()),
                    64 * 1024,
                )?;
                if status == 200 || status == 201 {
                    Ok(())
                } else {
                    Err(server_message(&out, status))
                }
            })();
            post(move |a| a.report_done(r));
        });
    }

    fn report_done(&mut self, r: Result<(), String>) {
        if let Some(w) = &self.window {
            let g = w.global::<Dc>();
            g.set_report_busy(false);
            if r.is_ok() {
                g.set_report_open(false);
            }
        }
        self.show_toast(match r {
            Ok(()) => t("rp.done"),
            Err(e) => tf("rp.err", &[("0", &e)]),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_votes_and_ignores_junk() {
        let v: Value = serde_json::json!({
            "votes": { "a-theme": [3, 1, 2, 0], "old": [1, 1], "../x": [1, 1], "b": "kaputt" },
            "mine": { "a-theme": 1, "c": 7, "d": 0 },
            "login": "someone"
        });
        let (votes, trend, mine) = parse(&v);
        assert_eq!(votes.len(), 2);
        assert_eq!(votes["a-theme"], (3, 1));
        assert_eq!(trend.len(), 1, "ältere Server ohne Trend-Zahlen");
        assert_eq!(trend["a-theme"], (2, 0));
        assert_eq!(mine["a-theme"], 1);
        assert_eq!(mine["c"], 1);
        assert!(!mine.contains_key("d"));
        let s = parse_stats(&serde_json::json!({ "stats": { "a-theme": [12, 3], "x": "kaputt" } }));
        assert_eq!(s.len(), 1);
        assert_eq!(s["a-theme"], (12, 3));
    }

    #[test]
    fn report_body_checks_reason_and_text() {
        let b: Value =
            serde_json::from_str(&report_body("a-theme", 0, "  geklaut ").unwrap()).unwrap();
        assert_eq!(b["reason"], "copyright");
        assert_eq!(b["text"], "geklaut");
        assert!(
            report_body("a-theme", 4, "   ").is_none(),
            "„Etwas anderes“ braucht Text"
        );
        assert!(report_body("a-theme", 4, "x").is_some());
        assert!(report_body("a-theme", 5, "x").is_none());
        assert!(report_body("../x", 1, "").is_none());
        let long: Value =
            serde_json::from_str(&report_body("a", 2, &"ä".repeat(900)).unwrap()).unwrap();
        assert_eq!(long["text"].as_str().unwrap().chars().count(), 500);
    }
}
