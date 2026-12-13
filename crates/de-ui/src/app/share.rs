// SPDX-License-Identifier: GPL-3.0-or-later
//! „Auf „Entdecken“ teilen“: Anmeldung mit GitHub (Gerätecode) und Upload an den
//! Freigabe-Server (`store::SHARE_URL`). Öffentlich wird ein Theme erst, wenn es dort von Hand
//! freigegeben wurde.
//!
//! Der GitHub-Schlüssel liegt in der Windows-Anmeldeinformationsverwaltung, nicht in einer
//! Datei. Er erlaubt nur, das öffentliche Profil zu lesen (keine Berechtigungen angefordert).

use super::discover::{color_key, color_label};
use super::*;
use crate::{Sh, ShOpt, ShQ, ShSub};
use de_ui::store;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Lizenz aller Themes auf „Entdecken“ (wie auf dem Server). Eine für alle, damit niemand
/// Lizenzen vergleichen muss: nutzen, ändern und weitergeben erlaubt, Urheber nennen.
pub const LICENSE: &str = "CC-BY-4.0";
/// Lesbare Fassung der Lizenz.
pub const LICENSE_URL: &str = "https://creativecommons.org/licenses/by/4.0/deed.de";
const CRED_TARGET: &str = "DisplayEngine/GitHub";
const GITHUB: &str = "https://github.com";

// Stufen des Dialogs (Sh.stage)
const LOADING: i32 = 0;
const SIGNED_OUT: i32 = 1;
const CODE: i32 = 2;
const FORM: i32 = 3;
const UPLOADING: i32 = 4;
const SENT: i32 = 5;
const UNAVAILABLE: i32 = 6;

#[derive(Default)]
pub struct State {
    item: Option<u64>,
    token: Option<String>,
    token_loaded: bool,
    client_id: String,
    max_upload: usize,
    verify_url: String,
    cancel: Option<Arc<AtomicBool>>,
    /// Antworten aus dem Fragebogen (Schlüssel → Tags, kommagetrennt), bleiben beim Wechsel
    /// der Kategorie.
    answers: BTreeMap<String, String>,
    /// Gewählte Kategorien (Schlüssel aus `store::CATEGORIES`), höchstens
    /// `store::MAX_CATEGORIES`.
    cats: Vec<&'static str>,
    /// Entwürfe je Bibliothekseintrag (einmal aus `share-drafts.json` gelesen).
    drafts: Option<Drafts>,
}

/// Was im Formular steht, solange noch nicht hochgeladen wurde. Bleibt, bis das Theme gesendet
/// oder aus der Bibliothek entfernt wurde.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Draft {
    pub title: String,
    pub description: String,
    /// Nur noch zum Lesen alter Entwürfe; jetzt `categories`.
    pub category: String,
    /// Schlüssel aus `store::CATEGORIES`
    pub categories: Vec<String>,
    /// Nur noch zum Lesen alter Entwürfe; Farben stehen jetzt in `answers["color"]`.
    pub color: String,
    pub answers: BTreeMap<String, String>,
    pub original_author: String,
}

/// Entwürfe, Schlüssel ist die Nummer des Bibliothekseintrags.
pub type Drafts = BTreeMap<u64, Draft>;

const DRAFTS_FILE: &str = "share-drafts.json";

pub fn load_drafts(dir: &std::path::Path) -> Drafts {
    std::fs::read(dir.join(DRAFTS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_drafts(dir: &std::path::Path, d: &Drafts) -> std::io::Result<()> {
    let path = dir.join(DRAFTS_FILE);
    if d.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let tmp = dir.join(format!("{DRAFTS_FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(d)?)?;
    std::fs::rename(tmp, path)
}

struct Mine {
    login: String,
    subs: Vec<(String, i32, String)>,
}

fn german() -> bool {
    i18n::current() == Lang::De
}

/// Fehlermeldung des Servers in der Sprache des Programms.
pub(super) fn server_message(body: &[u8], status: u16) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let key = if german() { "message" } else { "message_en" };
    let mut msg = v[key]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| tf("sh.err.status", &[("0", &status.to_string())]));
    if let Some(d) = v["details"].as_array() {
        for x in d.iter().filter_map(Value::as_str).take(6) {
            msg.push_str("\n• ");
            msg.push_str(x);
        }
    }
    msg
}

fn form_post(url: &str, form: &[(&str, &str)]) -> Result<Value, String> {
    let body: String = form
        .iter()
        .map(|(k, v)| format!("{k}={}", store::pct(v)))
        .collect::<Vec<_>>()
        .join("&");
    let (status, out) = store::request(
        "POST",
        url,
        &[
            ("Accept", "application/json"),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        Some(body.as_bytes()),
        64 * 1024,
    )?;
    if status != 200 {
        return Err(tf("sh.err.status", &[("0", &status.to_string())]));
    }
    serde_json::from_slice(&out).map_err(|e| e.to_string())
}

/// Eigene Einreichungen laden. `Ok(None)`: Schlüssel ungültig.
fn fetch_mine(token: &str) -> Result<Option<Mine>, String> {
    let auth = format!("Bearer {token}");
    let (status, body) = store::request(
        "GET",
        &format!("{}/api/submissions", store::share_url()),
        &[("Authorization", &auth)],
        None,
        1024 * 1024,
    )?;
    if status == 401 {
        return Ok(None);
    }
    if status != 200 {
        return Err(server_message(&body, status));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let subs = v["submissions"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| {
                    let st = match s["status"].as_str() {
                        Some("approved") => 1,
                        Some("rejected") => 2,
                        _ => 0,
                    };
                    (
                        s["title"].as_str().unwrap_or("").to_string(),
                        st,
                        s["reason"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(Mine {
        login: v["login"].as_str().unwrap_or("").to_string(),
        subs,
    }))
}

// ------------------------------------------------------------ Anmeldeinformationen (Windows)

#[cfg(windows)]
fn cred_read() -> Option<String> {
    use windows::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };
    use windows::core::HSTRING;
    let mut p: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: CredReadW füllt `p` bei Erfolg mit einem Zeiger, den wir mit CredFree freigeben.
    unsafe {
        CredReadW(&HSTRING::from(CRED_TARGET), CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let c = &*p;
        let blob = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        let s = String::from_utf8(blob.to_vec()).ok();
        CredFree(p as *const _);
        s.filter(|s| !s.is_empty())
    }
}

#[cfg(windows)]
fn cred_write(token: &str) {
    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };
    use windows::core::PWSTR;
    let mut target: Vec<u16> = CRED_TARGET.encode_utf16().chain(Some(0)).collect();
    let mut blob = token.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: Alle Zeiger zeigen auf Puffer, die bis nach dem Aufruf leben.
    let _ = unsafe { CredWriteW(&c, 0) };
}

#[cfg(windows)]
fn cred_delete() {
    use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    use windows::core::HSTRING;
    // SAFETY: nur ein Name wird übergeben.
    let _ = unsafe { CredDeleteW(&HSTRING::from(CRED_TARGET), CRED_TYPE_GENERIC, None) };
}

#[cfg(not(windows))]
fn cred_read() -> Option<String> {
    None
}
#[cfg(not(windows))]
fn cred_write(_token: &str) {}
#[cfg(not(windows))]
fn cred_delete() {}

// ------------------------------------------------------------------------------- Ablauf

impl App {
    /// Rechte Spalte der Bibliothek: Dialog zum Teilen des gewählten Themes öffnen.
    pub fn share_selected(&mut self) {
        let Some(item) = self.selected.and_then(|id| self.library.get(id)) else {
            return;
        };
        if item.kind != Kind::Theme {
            return;
        }
        let (id, path) = (item.id, item.path.clone());
        let draft = self.drafts().get(&id).cloned();
        let theme = de_theme::Package::load_theme_only(&path).ok();
        let Some(w) = &self.window else { return };
        let g = w.global::<Sh>();
        let name = theme
            .as_ref()
            .map(|t| t.meta.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        g.set_theme_name(name.clone().into());
        g.set_title(name.clone().into());
        g.set_description("".into());
        g.set_purpose(0);
        // Kategorie vorschlagen (aus Stichwörtern des Themes und dem Namen).
        let tags = theme
            .as_ref()
            .map(|t| t.meta.tags.clone())
            .unwrap_or_default();
        self.share.cats = vec![store::category_of("", &tags, &name)];
        g.set_cat_max(store::MAX_CATEGORIES as i32);
        self.share.answers.clear();
        // Stichwörter aus dem Editor gehen unverändert mit.
        g.set_tags(tags.join(", ").into());
        let origin = theme
            .as_ref()
            .map(|t| t.meta.origin.clone())
            .unwrap_or_default();
        g.set_origin(origin.clone().into());
        // Fork: Vorbild nennen; war es umgewandelt, ist dessen Urheber schon bekannt.
        let fork = theme.as_ref().and_then(|t| t.meta.fork_of.clone());
        let parent = fork
            .as_ref()
            .filter(|f| !f.id.is_empty())
            .and_then(|f| self.discover_entry(&f.id));
        g.set_fork(
            fork.as_ref()
                .map(|f| {
                    if f.author.is_empty() {
                        format!("„{}“", f.name)
                    } else {
                        format!("„{}“ ({})", f.name, f.author)
                    }
                })
                .unwrap_or_default()
                .into(),
        );
        // Umgewandelt: Urheber des Originals vorschlagen, aus dem Vorbild in „Entdecken“ oder
        // aus dem fremden Theme selbst (turing-smart-screen und JSON-Themes nennen ihn).
        let own_author = theme
            .as_ref()
            .filter(|t| t.meta.fork_of.is_none())
            .map(|t| t.meta.author.trim().to_string())
            .unwrap_or_default();
        g.set_original_author(
            if origin.is_empty() {
                String::new()
            } else {
                parent
                    .map(|p| p.original_author)
                    .filter(|a| !a.is_empty())
                    .unwrap_or(own_author)
            }
            .into(),
        );
        g.set_terms_open(false);
        match self.thumbs.get(&id) {
            Some(t) => {
                g.set_preview(t.image.clone());
                g.set_has_preview(true);
            }
            None => g.set_has_preview(false),
        }
        g.set_message("".into());
        g.set_message_error(false);
        // Gespeicherter Entwurf geht vor die Vorschläge.
        if let Some(d) = draft {
            g.set_title(d.title.into());
            g.set_description(d.description.into());
            let cats: Vec<&'static str> = d
                .categories
                .iter()
                .chain(std::iter::once(&d.category))
                .filter_map(|c| store::CATEGORIES.iter().find(|k| k.0 == c).map(|k| k.0))
                .fold(Vec::new(), |mut v, c| {
                    if !v.contains(&c) && v.len() < store::MAX_CATEGORIES {
                        v.push(c);
                    }
                    v
                });
            if !cats.is_empty() {
                self.share.cats = cats;
            }
            g.set_original_author(d.original_author.into());
            self.share.answers = d.answers;
            if !d.color.is_empty() {
                self.share.answers.entry("color".into()).or_insert(d.color);
            }
        }
        g.set_stage(LOADING);
        g.set_open(true);
        self.share.item = Some(id);
        self.push_cats("");
        self.push_questions();
        // Für die Vorschläge im Fragebogen: Liste von „Entdecken“ laden (ohne Bilder).
        self.discover_load_quietly();
        // Ab jetzt gibt es einen Entwurf.
        self.share_save_draft();
        self.auth_token();
        self.share_refresh();
    }

    /// Entwürfe, beim ersten Zugriff gelesen. Einträge, die nicht mehr in der Bibliothek
    /// sind, fallen dabei weg.
    fn drafts(&mut self) -> &mut Drafts {
        if self.share.drafts.is_none() {
            let mut d = self.dir.as_deref().map(load_drafts).unwrap_or_default();
            let n = d.len();
            d.retain(|id, _| self.library.get(*id).is_some());
            if d.len() != n
                && let Some(dir) = &self.dir
            {
                let _ = save_drafts(dir, &d);
            }
            self.share.drafts = Some(d);
        }
        self.share.drafts.get_or_insert_with(Default::default)
    }

    fn write_drafts(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let d = self.drafts().clone();
        // Ein verlorener Entwurf ist ärgerlich, aber kein Grund, das Formular zu stören.
        let _ = save_drafts(&dir, &d);
    }

    /// Formular als Entwurf zum geöffneten Theme ablegen (nur beim Teilen, nicht nach dem Senden).
    fn share_save_draft(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Sh>();
        let Some(id) = self.share.item else { return };
        if g.get_purpose() != 0 || g.get_stage() == SENT || self.library.get(id).is_none() {
            return;
        }
        let draft = Draft {
            title: g.get_title().to_string(),
            description: g.get_description().to_string(),
            category: self.share.cats.first().unwrap_or(&"").to_string(),
            categories: self.share.cats.iter().map(|c| c.to_string()).collect(),
            color: String::new(),
            answers: self
                .share
                .answers
                .iter()
                .filter(|(_, v)| !v.trim().is_empty())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            original_author: g.get_original_author().to_string(),
        };
        if self.drafts().get(&id) != Some(&draft) {
            self.drafts().insert(id, draft);
            self.write_drafts();
        }
    }

    /// Entwurf verwerfen (gesendet oder Theme entfernt).
    pub(super) fn share_forget(&mut self, id: u64) {
        if self.drafts().remove(&id).is_some() {
            self.write_drafts();
        }
    }

    /// Gespeicherte GitHub-Anmeldung (einmal aus der Anmeldeinformationsverwaltung gelesen).
    pub(super) fn auth_token(&mut self) -> Option<String> {
        if !self.share.token_loaded {
            self.share.token = cred_read();
            // Nur in Debug-Builds: Test-Anmeldung ohne GitHub.
            #[cfg(debug_assertions)]
            if let Ok(t) = std::env::var("DE_SHARE_TEST_TOKEN") {
                self.share.token = Some(t);
            }
            self.share.token_loaded = true;
        }
        self.share.token.clone()
    }

    /// Nur anmelden, um in „Entdecken“ zu bewerten. Danach schließt sich der Dialog.
    pub(super) fn vote_login(&mut self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Sh>();
        g.set_purpose(1);
        g.set_theme_name("".into());
        g.set_has_preview(false);
        g.set_message("".into());
        g.set_message_error(false);
        g.set_stage(LOADING);
        g.set_open(true);
        self.share.item = None;
        self.auth_token();
        self.share_refresh();
    }

    /// Gewählte Kategorien als Chips und die Auswahlliste (ohne gewählte, beim Tippen die
    /// passenden), mit Anzahl Themes und Likes aus „Entdecken“.
    fn push_cats(&self, text: &str) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Sh>();
        g.set_cats(strings(
            self.share
                .cats
                .iter()
                .map(|c| t(&format!("dc.cat.{c}")))
                .collect(),
        ));
        let q = store::fold_key(text);
        let opts: Vec<ShOpt> = store::CATEGORIES
            .iter()
            .filter(|(k, _)| !self.share.cats.contains(k))
            .filter_map(|(k, words)| {
                let label = t(&format!("dc.cat.{k}"));
                let hit = q.is_empty()
                    || store::fold_key(&label).contains(&q)
                    || words.iter().any(|w| store::fold_key(w).starts_with(&q));
                if !hit {
                    return None;
                }
                let (n, likes) = self.discover_category_stats(k);
                Some(ShOpt {
                    text: label.into(),
                    count: n as i32,
                    likes: likes as i32,
                    new: false,
                })
            })
            .collect();
        g.set_cat_options(ModelRc::new(VecModel::from(opts)));
        g.set_cat_text(text.into());
    }

    fn cat_of_label(label: &str) -> Option<&'static str> {
        store::CATEGORIES
            .iter()
            .map(|c| c.0)
            .find(|c| t(&format!("dc.cat.{c}")) == label)
    }

    fn share_cat_add(&mut self, label: String) {
        if let Some(c) = Self::cat_of_label(&label)
            && !self.share.cats.contains(&c)
            && self.share.cats.len() < store::MAX_CATEGORIES
        {
            self.share.cats.push(c);
        }
        self.push_cats("");
        self.push_questions();
    }

    fn share_cat_remove(&mut self, label: String) {
        if let Some(c) = Self::cat_of_label(&label) {
            self.share.cats.retain(|x| *x != c);
        }
        self.push_cats("");
        self.push_questions();
    }

    /// Fragen aller gewählten Kategorien (jede einmal) und die Farben: (Kategorie, Schlüssel).
    fn share_qs(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = store::questions_for(&self.share.cats);
        v.extend(store::COLOR_KEYS.iter().map(|k| ("", *k)));
        v
    }

    /// Fragen zu den gewählten Kategorien anzeigen, mit schon gegebenen Antworten.
    fn push_questions(&self) {
        let Some(w) = &self.window else { return };
        let qs: Vec<ShQ> = self
            .share_qs()
            .into_iter()
            .map(|(cat, k)| {
                let values = self.answer_values(k);
                let (label, hint) = if store::is_color_key(k) {
                    (t(&format!("sh.f.{k}")), t(&format!("sh.qh.{k}")))
                } else {
                    (
                        t(&format!("sh.q.{cat}.{k}")),
                        t(&format!("sh.qh.{cat}.{k}")),
                    )
                };
                ShQ {
                    key: k.into(),
                    label: label.into(),
                    hint: hint.into(),
                    options: self.opts(k, self.tag_options(k, "", &values)),
                    values: strings(values.iter().map(|v| shown(k, v)).collect()),
                    ..Default::default()
                }
            })
            .collect();
        w.global::<Sh>()
            .set_questions(ModelRc::new(VecModel::from(qs)));
    }

    /// Gewählte Antworten (Tags) auf eine Frage.
    fn answer_values(&self, key: &str) -> Vec<String> {
        self.share
            .answers
            .get(key)
            .map(|v| store::detail_values(v))
            .unwrap_or_default()
    }

    /// Eine Frage neu anzeigen: Tags, Eingabe, Vorschläge. Nur die eine Zeile ändern, sonst
    /// verliert das Eingabefeld den Fokus.
    fn push_question_row(&self, i: usize, text: &str) {
        let Some(w) = &self.window else { return };
        let Some(k) = self.share_keys().get(i).copied() else {
            return;
        };
        let values = self.answer_values(k);
        let m = w.global::<Sh>().get_questions();
        if let Some(mut q) = m.row_data(i) {
            q.options = self.opts(k, self.tag_options(k, text, &values));
            q.values = strings(values.iter().map(|v| shown(k, v)).collect());
            q.text = text.into();
            m.set_row_data(i, q);
        }
    }

    /// Gewählte Antworten der übergeordneten Fragen zu `key` (gefaltet), z. B. für „Figur“ die
    /// gewählten Spiele. Leer: nichts gewählt, dann zählen alle Themes.
    fn parent_choice(&self, key: &str) -> Vec<(&'static str, Vec<String>)> {
        store::parent_questions(&self.share.cats, key)
            .into_iter()
            .map(|p| {
                let v: Vec<String> = self
                    .answer_values(p)
                    .iter()
                    .map(|x| store::fold_key(x))
                    .collect();
                (p, v)
            })
            .filter(|(_, v)| !v.is_empty())
            .collect()
    }

    /// Fragen, deren Vorschläge von `key` abhängen, neu anzeigen (außer Zeile `skip`).
    fn push_children(&self, key: &str, skip: usize) {
        let Some(w) = &self.window else { return };
        let m = w.global::<Sh>().get_questions();
        for (j, k) in self.share_keys().into_iter().enumerate() {
            if j != skip && store::parent_questions(&self.share.cats, k).contains(&key) {
                let text = m
                    .row_data(j)
                    .map(|q| q.text.to_string())
                    .unwrap_or_default();
                self.push_question_row(j, &text);
            }
        }
    }

    /// Im Suchfeld getippt: Liste neu filtern. Ein Tag entsteht erst durch Auswahl.
    fn share_typed(&mut self, i: usize, text: String) {
        self.push_question_row(i, &text);
    }

    fn share_add_tag(&mut self, i: usize, tag: String) {
        let Some(k) = self.share_keys().get(i).copied() else {
            return;
        };
        let mut values = self.answer_values(k);
        // Komma gehört nie in einen Tag (es trennt sie beim Speichern).
        add_tag(&mut values, &stored(k, &tag.replace(',', " ")));
        self.share
            .answers
            .insert(k.to_string(), store::join_values(&values));
        self.push_question_row(i, "");
        self.push_children(k, i);
    }

    /// Frage mit getipptem, aber nicht ausgewähltem Text (Bezeichnung, Text).
    fn share_pending_tag(&self) -> Option<(String, String)> {
        let w = self.window.as_ref()?;
        let m = w.global::<Sh>().get_questions();
        (0..m.row_count())
            .filter_map(|i| m.row_data(i))
            .find(|q| !q.text.trim().is_empty())
            .map(|q| (q.label.to_string(), q.text.trim().to_string()))
    }

    fn share_remove_tag(&mut self, i: usize, tag: String) {
        let Some(k) = self.share_keys().get(i).copied() else {
            return;
        };
        let mut values = self.answer_values(k);
        values.retain(|v| shown(k, v) != tag);
        self.share
            .answers
            .insert(k.to_string(), store::join_values(&values));
        let text = self
            .window
            .as_ref()
            .and_then(|w| w.global::<Sh>().get_questions().row_data(i))
            .map(|q| q.text.to_string())
            .unwrap_or_default();
        self.push_question_row(i, &text);
        self.push_children(k, i);
    }

    /// Auswahlliste einer Frage: vorhandene Antworten (aus „Entdecken“) mit Anzahl, ohne schon
    /// gewählte. Ohne Eingabe die häufigsten; beim Tippen die passenden und, wenn es die Antwort
    /// noch nicht gibt, oben „neu anlegen“.
    fn opts(&self, key: &str, v: Vec<(String, usize, bool)>) -> ModelRc<ShOpt> {
        let parents = self.parent_choice(key);
        let keep = |e: &store::Entry| related(e, &parents);
        let likes = self.discover_likes(key, &keep);
        ModelRc::new(VecModel::from(
            v.into_iter()
                .map(|(text, count, new)| ShOpt {
                    likes: likes.get(&store::fold_key(&text)).copied().unwrap_or(0) as i32,
                    text: text.into(),
                    count: count as i32,
                    new,
                })
                .collect::<Vec<_>>(),
        ))
    }

    fn tag_options(&self, key: &str, text: &str, chosen: &[String]) -> Vec<(String, usize, bool)> {
        let chosen: Vec<String> = chosen
            .iter()
            .map(|c| store::fold_key(&shown(key, c)))
            .collect();
        let mut known: Vec<(String, usize)> = Vec::new();
        // Figuren nur aus Themes mit dem gewählten Spiel bzw. Anime (sonst Cyberpunk bei Kirby).
        let parents = self.parent_choice(key);
        let keep = |e: &store::Entry| related(e, &parents);
        for (a, n) in self.discover_answers(key, &keep) {
            let a = shown(key, &a);
            match known
                .iter_mut()
                .find(|k| store::fold_key(&k.0) == store::fold_key(&a))
            {
                Some(k) => k.1 += n,
                None => known.push((a, n)),
            }
        }
        // Bekannte Farben gibt es immer zur Auswahl, auch wenn noch kein Theme sie nutzt.
        if store::is_color_key(key) {
            for (c, _) in store::COLORS {
                let l = color_label(c);
                if !known.iter().any(|k| k.0 == l) {
                    known.push((l, 0));
                }
            }
        }
        let n = if store::is_color_key(key) {
            store::COLORS.len()
        } else {
            12
        };
        tag_options(known, &chosen, text, n)
    }

    /// Fragen der gewählten Kategorien und am Ende immer Haupt- und Akzentfarben.
    fn share_keys(&self) -> Vec<&'static str> {
        self.share_qs().into_iter().map(|(_, k)| k).collect()
    }

    /// Antworten zum Senden: nur die Fragen der gewählten Kategorien und die Farben.
    fn share_details(&self) -> BTreeMap<String, String> {
        let keys = self.share_keys();
        let d: BTreeMap<String, String> = self
            .share
            .answers
            .iter()
            .filter(|(k, _)| keys.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        store::clean_details(d)
    }

    /// Einstellungen des Servers und (falls angemeldet) eigene Einreichungen laden.
    fn share_refresh(&mut self) {
        let token = self.share.token.clone();
        std::thread::spawn(move || {
            let cfg = store::get(&format!("{}/api/config", store::share_url()), 64 * 1024)
                .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()));
            let mine = match (&cfg, &token) {
                (Ok(_), Some(t)) => Some(fetch_mine(t)),
                _ => None,
            };
            post(move |a| a.share_loaded(cfg, mine));
        });
    }

    fn share_loaded(
        &mut self,
        cfg: Result<Value, String>,
        mine: Option<Result<Option<Mine>, String>>,
    ) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Sh>();
        let cfg = match cfg {
            Ok(c) => c,
            Err(e) => {
                g.set_stage(UNAVAILABLE);
                g.set_message(tf("sh.err.server", &[("0", &e)]).into());
                return;
            }
        };
        if !cfg["enabled"].as_bool().unwrap_or(false) {
            g.set_stage(UNAVAILABLE);
            g.set_message(t("sh.err.off").into());
            return;
        }
        self.share.client_id = cfg["client_id"].as_str().unwrap_or("").to_string();
        self.share.max_upload = cfg["max_upload"].as_u64().unwrap_or(25 << 20) as usize;
        match mine {
            Some(Ok(Some(m))) if g.get_purpose() == 1 => {
                // Nur zum Bewerten angemeldet: fertig.
                g.set_open(false);
                self.show_toast(tf("vt.signed_in", &[("0", &m.login)]));
                self.votes_reload();
            }
            Some(Ok(Some(m))) => self.share_show_mine(m),
            Some(Ok(None)) => {
                // Der Server kennt den Schlüssel nicht (mehr). Gespeichert bleibt er trotzdem:
                // Ein kurzer Fehler beim Prüfen darf nicht dauerhaft abmelden. Eine neue
                // Anmeldung überschreibt ihn, „Abmelden“ löscht ihn.
                self.share.token = None;
                g.set_stage(SIGNED_OUT);
            }
            Some(Err(e)) => {
                g.set_stage(FORM);
                g.set_message(e.into());
                g.set_message_error(true);
            }
            None => g.set_stage(SIGNED_OUT),
        }
    }

    fn share_show_mine(&mut self, m: Mine) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Sh>();
        g.set_login(m.login.into());
        let rows: Vec<ShSub> = m
            .subs
            .into_iter()
            .map(|(title, status, reason)| ShSub {
                title: title.into(),
                status,
                reason: reason.into(),
            })
            .collect();
        g.set_subs(ModelRc::new(VecModel::from(rows)));
        if g.get_stage() != SENT {
            g.set_stage(FORM);
        }
    }

    fn share_login(&mut self) {
        let client = self.share.client_id.clone();
        if client.is_empty() {
            return;
        }
        if let Some(w) = &self.window {
            w.global::<Sh>().set_stage(LOADING);
        }
        std::thread::spawn(move || {
            let r = form_post(
                &format!("{GITHUB}/login/device/code"),
                &[("client_id", &client), ("scope", "")],
            );
            post(move |a| a.share_code(r));
        });
    }

    fn share_code(&mut self, r: Result<Value, String>) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Sh>();
        let v = match r {
            Ok(v) if v["device_code"].is_string() => v,
            Ok(v) => {
                g.set_stage(SIGNED_OUT);
                g.set_message(
                    tf(
                        "sh.err.login",
                        &[("0", v["error_description"].as_str().unwrap_or("?"))],
                    )
                    .into(),
                );
                g.set_message_error(true);
                return;
            }
            Err(e) => {
                g.set_stage(SIGNED_OUT);
                g.set_message(tf("sh.err.login", &[("0", &e)]).into());
                g.set_message_error(true);
                return;
            }
        };
        let device = v["device_code"].as_str().unwrap_or("").to_string();
        let mut interval = v["interval"].as_u64().unwrap_or(5).max(1);
        let expires = v["expires_in"].as_u64().unwrap_or(900);
        self.share.verify_url = v["verification_uri"]
            .as_str()
            .filter(|u| u.starts_with("https://github.com/"))
            .unwrap_or("https://github.com/login/device")
            .to_string();
        g.set_code(v["user_code"].as_str().unwrap_or("").into());
        g.set_copied(false);
        g.set_message("".into());
        g.set_stage(CODE);
        help::open_external(&self.share.verify_url);
        if let Some(c) = self.share.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.share.cancel = Some(cancel.clone());
        let client = self.share.client_id.clone();
        std::thread::spawn(move || {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(expires);
            while std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_secs(interval));
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let r = form_post(
                    &format!("{GITHUB}/login/oauth/access_token"),
                    &[
                        ("client_id", &client),
                        ("device_code", &device),
                        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ],
                );
                match r {
                    Ok(v) if v["access_token"].is_string() => {
                        let tok = v["access_token"].as_str().unwrap_or("").to_string();
                        post(move |a| a.share_token(tok));
                        return;
                    }
                    Ok(v) => match v["error"].as_str() {
                        Some("authorization_pending") => {}
                        Some("slow_down") => interval += 5,
                        _ => {
                            let e = v["error_description"]
                                .as_str()
                                .or(v["error"].as_str())
                                .unwrap_or("?")
                                .to_string();
                            post(move |a| a.share_login_failed(e));
                            return;
                        }
                    },
                    // Netzwerk kurz weg: weiter versuchen
                    Err(_) => {}
                }
            }
            post(|a| a.share_login_failed(t("sh.err.expired")));
        });
    }

    fn share_login_failed(&mut self, e: String) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Sh>();
        if g.get_stage() == CODE {
            g.set_stage(SIGNED_OUT);
            g.set_message(tf("sh.err.login", &[("0", &e)]).into());
            g.set_message_error(true);
        }
    }

    fn share_token(&mut self, token: String) {
        cred_write(&token);
        self.share.token = Some(token);
        self.share.cancel = None;
        if let Some(w) = &self.window {
            w.global::<Sh>().set_stage(LOADING);
        }
        self.share_refresh();
    }

    fn share_logout(&mut self) {
        cred_delete();
        self.share.token = None;
        self.votes_reload();
        if let Some(w) = &self.window {
            let g = w.global::<Sh>();
            g.set_login("".into());
            g.set_subs(ModelRc::default());
            g.set_message("".into());
            g.set_stage(SIGNED_OUT);
        }
    }

    fn share_close(&mut self) {
        self.share_save_draft();
        if let Some(c) = self.share.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        if let Some(w) = &self.window {
            w.global::<Sh>().set_open(false);
        }
    }

    fn share_submit(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Sh>();
        // Getippt, aber nicht aus der Liste gewählt: nicht stillschweigend weglassen.
        if let Some((label, text)) = self.share_pending_tag() {
            g.set_message(tf("sh.err.tag_pending", &[("0", &label), ("1", &text)]).into());
            g.set_message_error(true);
            return;
        }
        let (Some(token), Some(item)) = (
            self.share.token.clone(),
            self.share.item.and_then(|id| self.library.get(id)),
        ) else {
            return;
        };
        let title = g.get_title().trim().to_string();
        if title.is_empty() {
            g.set_message(t("sh.err.title").into());
            g.set_message_error(true);
            return;
        }
        let origin = g.get_origin().trim().to_string();
        let original = g.get_original_author().trim().to_string();
        // Mit „Hochladen“ werden die Bedingungen angenommen (Lizenz, Rechte, Inhalt).
        if !origin.is_empty() && original.is_empty() {
            g.set_message(t("sh.err.ported").into());
            g.set_message_error(true);
            return;
        }
        let desc = g.get_description().trim().to_string();
        if desc.is_empty() {
            g.set_message(t("sh.err.desc").into());
            g.set_message_error(true);
            return;
        }
        let tags = g.get_tags().trim().to_string();
        // Erste Kategorie auch einzeln, für ältere Server.
        let category = self.share.cats.first().copied().unwrap_or("");
        let categories = self.share.cats.join(",");
        let details = serde_json::to_string(&self.share_details()).unwrap_or_default();
        let path = item.path.clone();
        let max = self.share.max_upload.max(1);
        self.share_save_draft();
        g.set_message("".into());
        g.set_stage(UPLOADING);
        std::thread::spawn(move || {
            let r = (|| -> Result<(), String> {
                let data = package_with_preview(&path)?;
                if data.len() > max {
                    return Err(tf("sh.err.size", &[("0", &(max >> 20).to_string())]));
                }
                let auth = format!("Bearer {token}");
                let (title, desc, tags) =
                    (store::pct(&title), store::pct(&desc), store::pct(&tags));
                let (origin, original) = (store::pct(&origin), store::pct(&original));
                let details = store::pct(&details);
                let (status, body) = store::request(
                    "POST",
                    &format!("{}/api/submissions", store::share_url()),
                    &[
                        ("Authorization", &auth),
                        ("Content-Type", "application/zip"),
                        ("X-DE-Title", &title),
                        ("X-DE-Description", &desc),
                        ("X-DE-Tags", &tags),
                        ("X-DE-Category", category),
                        ("X-DE-Categories", &categories),
                        ("X-DE-Details", &details),
                        ("X-DE-License", LICENSE),
                        ("X-DE-Origin", &origin),
                        ("X-DE-Original-Author", &original),
                    ],
                    Some(&data),
                    256 * 1024,
                )?;
                if status == 201 {
                    Ok(())
                } else {
                    Err(server_message(&body, status))
                }
            })();
            post(move |a| a.share_sent(r));
        });
    }

    fn share_sent(&mut self, r: Result<(), String>) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Sh>();
        match r {
            Ok(()) => {
                // Gesendet: Entwurf wird nicht mehr gebraucht.
                if let Some(id) = self.share.item {
                    self.share_forget(id);
                }
                g.set_stage(SENT);
                g.set_message(t("sh.sent").into());
                g.set_message_error(false);
                self.share_refresh();
            }
            Err(e) => {
                g.set_stage(FORM);
                g.set_message(e.into());
                g.set_message_error(true);
            }
        }
    }
}

/// Auswahlliste aus (Antwort, Anzahl) bauen; `chosen` sind schon gewählte (mit `fold_key`).
fn tag_options(
    known: Vec<(String, usize)>,
    chosen: &[String],
    text: &str,
    n: usize,
) -> Vec<(String, usize, bool)> {
    let text = text.trim().replace(',', " ");
    let typed = store::fold(&text);
    let exists = known
        .iter()
        .any(|(a, _)| store::fold_key(a) == store::fold_key(&text))
        || chosen.contains(&store::fold_key(&text));
    let rest: Vec<(String, usize)> = known
        .into_iter()
        .filter(|(a, _)| !chosen.contains(&store::fold_key(a)))
        .collect();
    if typed.is_empty() {
        return popular_answers(rest, n)
            .into_iter()
            .map(|(a, c)| (a, c, false))
            .collect();
    }
    let mut hits: Vec<(bool, usize, String)> = rest
        .into_iter()
        .filter_map(|(a, c)| {
            let f = store::fold(&a);
            f.contains(&typed).then(|| (f.starts_with(&typed), c, a))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    // Treffer zuerst, damit Enter den vorhandenen Eintrag nimmt; „neu anlegen“ danach.
    let mut out: Vec<(String, usize, bool)> = hits
        .into_iter()
        .take(20)
        .map(|(_, c, a)| (a, c, false))
        .collect();
    if !exists && store::fold_key(&text).chars().count() > 0 {
        out.push((text.chars().take(60).collect(), 0, true));
    }
    out
}

/// Häufigste Antworten (für Vorschläge ohne Eingabe), höchstens `n`; gleich häufige in der
/// gegebenen Reihenfolge.
fn popular_answers(mut known: Vec<(String, usize)>, n: usize) -> Vec<(String, usize)> {
    known.sort_by_key(|k| std::cmp::Reverse(k.1));
    known.truncate(n);
    known
}

/// Antwort so, wie sie im Formular steht (Farben übersetzt).
fn shown(key: &str, v: &str) -> String {
    if store::is_color_key(key) {
        color_label(v)
    } else {
        v.to_string()
    }
}

/// Antwort so, wie sie gespeichert und gesendet wird (bekannte Farben als Schlüssel).
fn stored(key: &str, v: &str) -> String {
    if store::is_color_key(key) {
        color_key(v)
    } else {
        v.trim().to_string()
    }
}

/// Tag anhängen, außer er ist schon da (auch anders geschrieben) oder es sind schon genug.
fn add_tag(values: &mut Vec<String>, tag: &str) {
    let tag: String = tag.trim().chars().take(60).collect();
    let key = store::fold_key(&tag);
    if key.is_empty()
        || values.len() >= store::MAX_VALUES
        || values.iter().any(|v| store::fold_key(v) == key)
    {
        return;
    }
    values.push(tag);
}

/// Passt das Theme zu den gewählten übergeordneten Antworten? Ohne Auswahl immer.
fn related(e: &store::Entry, parents: &[(&str, Vec<String>)]) -> bool {
    parents.is_empty()
        || parents
            .iter()
            .any(|(p, vals)| vals.iter().any(|v| e.has_value(p, v)))
}

fn strings(v: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        v.into_iter().map(SharedString::from).collect::<Vec<_>>(),
    ))
}

/// Theme-Datei mit frisch gerendertem Vorschaubild (wie im Editor) als Bytes.
fn package_with_preview(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let mut pkg = de_theme::Package::load(path).map_err(|e| e.to_string())?;
    // Auf „Entdecken“ steht jedes Theme unter derselben Lizenz; die Datei sagt es auch.
    pkg.theme.meta.license = LICENSE.to_string();
    let img = de_theme::Renderer::new(pkg.clone(), german())
        .render(&Default::default(), &de_theme::clock::now());
    // Volle Größe: „Entdecken“ zeigt das Bild auch groß (Vollansicht).
    let png = de_theme::preview_png(&img);
    // Kurze Animation für „Entdecken“ (nur wenn sich etwas bewegt).
    let gif = preview_gif(&pkg);
    let tmp = std::env::temp_dir().join(format!(
        "display-engine-share-{}.detheme",
        std::process::id()
    ));
    pkg.save_with_previews(&tmp, Some(&png), gif.as_deref())
        .map_err(|e| e.to_string())?;
    let data = std::fs::read(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    data
}

/// Bilder pro Sekunde und Länge der Vorschau-Animation.
const ANIM_FPS: u32 = 12;
const ANIM_FRAMES: u32 = 36;
/// Lange Seite der Animation in Pixeln (Kachel und Vollansicht in „Entdecken“).
const ANIM_LONG: u32 = 640;
/// Größer wird die Animation nicht hochgeladen (sonst nur das Standbild).
const ANIM_MAX_BYTES: usize = 4 << 20;

/// Beispielwert eines Sensors zur Zeit `t` (Sekunden): ruhig schwankend, je Sensor versetzt,
/// damit Balken, Ringe und Kurven in der Vorschau leben.
fn demo_value(id: &str, t: f64) -> f64 {
    use de_sensors::Unit;
    let phase = id
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as f64;
    let w = (t * std::f64::consts::TAU / 3.0 + phase).sin();
    let total = id.ends_with(".total");
    match de_sensors::unit_of(id) {
        Some(Unit::Percent) => 45.0 + 30.0 * w,
        Some(Unit::Celsius) => 52.0 + 12.0 * w,
        Some(Unit::Mhz) => 3800.0 + 600.0 * w,
        Some(Unit::Watt) => 120.0 + 45.0 * w,
        Some(Unit::Rpm) => 1400.0 + 300.0 * w,
        Some(Unit::Fps) => 120.0 + 25.0 * w,
        Some(Unit::Volt) => 1.2 + 0.05 * w,
        Some(Unit::Kmh) => 14.0 + 5.0 * w,
        Some(Unit::PerMinute) => 180.0 + 40.0 * w,
        Some(Unit::Seconds) => 5.0 * 3600.0 + t,
        Some(Unit::BytesPerSec) => 25e6 + 20e6 * w,
        Some(Unit::Bytes) if total => 32e9,
        Some(Unit::Bytes) => 14e9 + 3e9 * w,
        None => 50.0 + 30.0 * w,
    }
}

/// Uhrzeit `secs` Sekunden nach `base` (nur Sekunden, Minuten und Stunden laufen weiter).
fn time_after(base: &de_theme::clock::LocalTime, secs: u32) -> de_theme::clock::LocalTime {
    let mut t = *base;
    let s = t.second as u32 + secs;
    t.second = (s % 60) as u8;
    let m = t.minute as u32 + s / 60;
    t.minute = (m % 60) as u8;
    t.hour = ((t.hour as u32 + m / 60) % 24) as u8;
    t
}

/// Kurze Vorschau-Animation als GIF (Endlosschleife). `None`, wenn sich nichts bewegt
/// oder die Datei zu groß würde.
pub(crate) fn preview_gif(pkg: &de_theme::Package) -> Option<Vec<u8>> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};
    let mut r = de_theme::Renderer::new(pkg.clone(), german());
    // Videos im Theme laufen in der Vorschau mit (wie auf dem Display).
    let mut videos = de_ui::theme_video::VideoLayers::open(&r);
    let sensors = r.sensors();
    let base = de_theme::clock::now();
    let (w, h) = r.size();
    let scale = (ANIM_LONG as f32 / w.max(h).max(1) as f32).min(1.0);
    let (sw, sh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    let mut frames = Vec::with_capacity(ANIM_FRAMES as usize);
    for k in 0..ANIM_FRAMES {
        let t = k as f64 / ANIM_FPS as f64;
        let values: de_sensors::Readings = sensors
            .iter()
            .map(|id| (id.clone(), demo_value(id, t)))
            .collect();
        r.set_anim_time(t);
        videos.update(&mut r, std::time::Duration::from_secs_f64(t));
        let img = r.redraw(&values, &time_after(&base, k / ANIM_FPS));
        let img = if scale < 1.0 {
            image::imageops::resize(&img, sw, sh, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        frames.push(img);
    }
    // Ohne Bewegung reicht das Standbild.
    if frames.windows(2).all(|p| p[0] == p[1]) {
        return None;
    }
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new_with_speed(&mut out, 10);
        enc.set_repeat(Repeat::Infinite).ok()?;
        let delay = Delay::from_numer_denom_ms(1000, ANIM_FPS);
        for f in frames {
            enc.encode_frame(Frame::from_parts(f, 0, 0, delay)).ok()?;
        }
    }
    (out.len() <= ANIM_MAX_BYTES).then_some(out)
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<Sh>();
    g.on_sign_in(|| {
        with_app(|a| a.share_login());
    });
    g.on_open_license(|| help::open_external(LICENSE_URL));
    g.on_open_github(|| {
        with_app(|a| {
            if !a.share.verify_url.is_empty() {
                help::open_external(&a.share.verify_url);
            }
        });
    });
    g.on_cat_typed(|text| {
        with_app(|a| a.push_cats(text.as_str()));
    });
    g.on_cat_add(|text| {
        with_app(|a| a.share_cat_add(text.to_string()));
    });
    g.on_cat_remove(|text| {
        with_app(|a| a.share_cat_remove(text.to_string()));
    });
    g.on_typed(|i, text| {
        with_app(|a| a.share_typed(i.max(0) as usize, text.to_string()));
    });
    g.on_add_tag(|i, text| {
        with_app(|a| a.share_add_tag(i.max(0) as usize, text.to_string()));
    });
    g.on_remove_tag(|i, text| {
        with_app(|a| a.share_remove_tag(i.max(0) as usize, text.to_string()));
    });
    g.on_logout(|| {
        with_app(|a| a.share_logout());
    });
    g.on_submit(|| {
        with_app(|a| a.share_submit());
    });
    g.on_close(|| {
        with_app(|a| a.share_close());
    });
    g.on_changed(|| {
        with_app(|a| a.share_save_draft());
    });
    g.on_again(|| {
        with_app(|a| {
            if let Some(w) = &a.window {
                let g = w.global::<Sh>();
                g.set_message("".into());
                g.set_stage(FORM);
            }
        });
    });
}

#[cfg(test)]
mod anim_tests {
    use super::*;

    fn pkg_with(kind: &str) -> de_theme::Package {
        let mut theme = de_theme::edit::blank(800, 200, "Test");
        theme.layers.push(
            de_theme::edit::new_layer(kind, &theme.canvas)
                .unwrap()
                .into(),
        );
        de_theme::Package {
            theme,
            assets: BTreeMap::new(),
        }
    }

    #[test]
    fn moving_theme_gets_small_looping_gif_static_one_none() {
        let gif = preview_gif(&pkg_with("bar")).expect("Balken bewegt sich");
        assert!(gif.starts_with(b"GIF89a"));
        let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&gif)).unwrap();
        let frames = image::AnimationDecoder::into_frames(dec)
            .collect_frames()
            .unwrap();
        assert_eq!(frames.len(), ANIM_FRAMES as usize);
        let (w, h) = frames[0].buffer().dimensions();
        assert_eq!(
            (w, h),
            (640, 160),
            "lange Seite 640, Seitenverhältnis bleibt"
        );
        assert!(
            preview_gif(&pkg_with("rect")).is_none(),
            "Rechteck steht still"
        );
    }

    #[test]
    fn clock_time_rolls_over() {
        let base = de_theme::clock::LocalTime {
            year: 2026,
            month: 1,
            day: 1,
            weekday: 4,
            hour: 23,
            minute: 59,
            second: 59,
        };
        let t = time_after(&base, 2);
        assert_eq!((t.hour, t.minute, t.second), (0, 0, 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_follow_the_chosen_game() {
        let e = |game: &str| store::Entry {
            details: [("game".to_string(), game.to_string())].into(),
            ..Default::default()
        };
        let kirby = vec![("game", vec![store::fold_key("Kirby")])];
        assert!(related(&e("Kirby, Metroid"), &kirby));
        assert!(!related(&e("Cyberpunk 2077"), &kirby));
        // Noch kein Spiel gewählt: alle Figuren als Vorschlag.
        assert!(related(&e("Cyberpunk 2077"), &[]));
    }

    #[test]
    fn tags_skip_duplicates_and_stop_at_max() {
        let mut v = vec!["Genshin Impact".to_string()];
        add_tag(&mut v, " genshin-impact ");
        add_tag(&mut v, "");
        add_tag(&mut v, "Honkai");
        assert_eq!(v, ["Genshin Impact", "Honkai"]);
        for i in 0..10 {
            add_tag(&mut v, &format!("t{i}"));
        }
        assert_eq!(v.len(), store::MAX_VALUES);
        assert_eq!(
            popular_answers(vec![("a".into(), 1), ("b".into(), 5), ("c".into(), 5)], 2),
            [("b".to_string(), 5), ("c".to_string(), 5)]
        );
        let known = vec![
            ("Naruto".to_string(), 3),
            ("Nana".to_string(), 1),
            ("Bleach".to_string(), 2),
        ];
        // Getippt: passende zuerst nach Anfang/Anzahl (Enter nimmt den ersten Treffer), danach
        // „neu anlegen“, wenn es das noch nicht gibt; ohne Treffer steht „neu“ allein oben.
        let o = tag_options(known.clone(), &[], "na", 12);
        assert_eq!(o[0].0, "Naruto");
        assert_eq!(o[1].0, "Nana");
        assert_eq!(o[2], ("na".to_string(), 0, true));
        assert_eq!(o.len(), 3);
        assert_eq!(
            tag_options(known.clone(), &[], "xy", 12)[0],
            ("xy".to_string(), 0, true)
        );
        // Genau vorhanden (anders geschrieben): kein „neu“.
        assert!(!tag_options(known.clone(), &[], "naRUTO", 12)[0].2);
        // Schon gewählt: nicht in der Liste und nicht neu.
        assert!(tag_options(known.clone(), &[store::fold_key("Naruto")], "naruto", 12).is_empty());
        // Ohne Eingabe: häufigste.
        assert_eq!(tag_options(known, &[], "", 2)[0].0, "Naruto");
    }

    #[test]
    fn drafts_round_trip_and_vanish_when_empty() {
        let dir = std::env::temp_dir().join(format!("de-drafts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_drafts(&dir).is_empty());
        let mut d = Drafts::new();
        d.insert(
            7,
            Draft {
                title: "Neon Anime".into(),
                categories: vec!["anime".into(), "music".into()],
                color: "pink".into(),
                answers: [("anime".to_string(), "Frieren".to_string())].into(),
                ..Default::default()
            },
        );
        save_drafts(&dir, &d).unwrap();
        assert_eq!(load_drafts(&dir), d);
        // Ohne Entwürfe keine Datei.
        save_drafts(&dir, &Drafts::new()).unwrap();
        assert!(!dir.join(DRAFTS_FILE).exists());
        save_drafts(&dir, &Drafts::new()).unwrap();
        // Kaputte Datei: leer statt Fehler.
        std::fs::write(dir.join(DRAFTS_FILE), b"{kaputt").unwrap();
        assert!(load_drafts(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
