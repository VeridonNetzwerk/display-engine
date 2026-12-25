// SPDX-License-Identifier: GPL-3.0-or-later
//! Mehrere Displays: Playlists je Display, Profile, virtuelle Displays, Autostart und die
//! Befehle von `de.exe`.

use super::*;
use crate::{Pl, PlEntry, PlItem, Pr, PrItem, Vd};
use de_core::ipc::{PlayAction, Request, Response};
use de_core::playlists::{self, DEFAULT_SECONDS, MAX_SECONDS, MIN_SECONDS};
use de_core::profiles::{Profile, ProfileDisplay, format_time, parse_time};
use de_devices::catalog::Catalog;
use serde_json::json;
use slint::TimerMode;
use std::time::Instant;

/// Auftragsnummer für Bilder, die nur ans Display gehen (nicht in die Vorschau).
const BACKGROUND_SEQ: u64 = u64::MAX;

/// Eine laufende Playlist auf einem Display.
pub struct Playing {
    pub playlist: u64,
    order: Vec<usize>,
    pos: usize,
    pub paused: bool,
    next_at: Instant,
    /// Restzeit beim Pausieren.
    left: Duration,
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

fn profile_summary(p: &Profile) -> String {
    let n = p.displays.len();
    tf(
        if n == 1 {
            "prof.summary_one"
        } else {
            "prof.summary"
        },
        &[("n", &n.to_string())],
    )
}

fn duration_text(secs: u64) -> String {
    if secs < 60 {
        format!("{secs} s")
    } else if secs < 3600 {
        format!("{}:{:02} min", secs / 60, secs % 60)
    } else {
        format!("{}:{:02} h", secs / 3600, secs / 60 % 60)
    }
}

impl App {
    // ------------------------------------------------------------------ Takt

    /// Startet den Sekundentakt für Playlists und zeitgesteuerte Profile.
    pub fn start_player(&mut self) {
        self.player_timer
            .start(TimerMode::Repeated, Duration::from_secs(1), || {
                with_app(|a| a.player_tick());
            });
    }

    fn player_tick(&mut self) {
        let now = Instant::now();
        let due: Vec<String> = self
            .playing
            .iter()
            .filter(|(_, p)| !p.paused && p.next_at <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for key in due {
            self.playlist_step(&key, 1);
        }
        let t = de_theme::clock::now();
        let minute = t.hour as u32 * 60 + t.minute as u32;
        match self.profile_minute {
            Some(last) if last != minute => {
                self.profile_minute = Some(minute);
                if let Some(i) = self.profiles.due(last, minute) {
                    let r = self.apply_profile(i);
                    self.show_toast(r.unwrap_or_else(|e| e));
                }
            }
            None => self.profile_minute = Some(minute),
            _ => {}
        }
        self.routine_tick();
    }

    // ------------------------------------------------------------------ Bild an ein Display

    /// Zeigt einen Bibliothekseintrag auf einem bestimmten Display (mit dessen Drehung und
    /// Helligkeit). `false`, wenn Display oder Eintrag fehlen.
    pub(super) fn render_to(&mut self, key: &str, id: u64) -> bool {
        let Some(model) = self.device(key).and_then(|d| d.info.model.clone()) else {
            return false;
        };
        let Some(placement) = self.placement_for(id) else {
            return false;
        };
        let Some(item) = self.library.get(id) else {
            return false;
        };
        let _ = self.render.send(RenderJob {
            seq: BACKGROUND_SEQ,
            entry: item.clone(),
            model,
            placement,
            brightness: self.settings.display(key).brightness,
            color: Some(self.fix_for(key)),
            send_to: Some(key.to_string()),
        });
        true
    }

    fn set_brightness_for(&mut self, key: &str, b: u8) {
        let b = b.min(100);
        self.settings.display_mut(key).brightness = b;
        self.schedule_save();
        let _ = self.engine.send(Cmd::Brightness {
            key: key.to_string(),
            percent: b,
        });
        if self.current_key().as_deref() == Some(key) {
            if let Some(w) = &self.window {
                w.set_brightness(b as f32);
            }
            if let Some(tr) = &self.tray {
                tr.set_brightness_checked(b);
            }
        }
    }

    // ------------------------------------------------------------------ Playlists abspielen

    pub fn play_playlist(&mut self, key: &str, id: u64) -> Result<String, String> {
        let pl = self
            .playlists
            .get(id)
            .ok_or_else(|| t("pl.err.unknown"))?
            .clone();
        if pl.entries.is_empty() {
            return Err(tf("pl.err.empty", &[("name", &pl.name)]));
        }
        if self.device(key).is_none() {
            return Err(t("cli.err.no_display"));
        }
        self.playing.insert(
            key.to_string(),
            Playing {
                playlist: id,
                order: playlists::order(pl.entries.len(), pl.shuffle, seed(), None),
                pos: 0,
                paused: false,
                next_at: Instant::now(),
                left: Duration::ZERO,
            },
        );
        self.settings.display_mut(key).playlist = Some(id);
        self.schedule_save();
        self.show_entry(key);
        self.push_playlists();
        Ok(tf(
            "pl.started",
            &[("name", &pl.name), ("display", &self.display_label(key))],
        ))
    }

    /// Zeigt den aktuellen Eintrag der Playlist auf `key` und stellt den nächsten Wechsel.
    fn show_entry(&mut self, key: &str) {
        let Some(p) = self.playing.get(key) else {
            return;
        };
        let Some(pl) = self.playlists.get(p.playlist) else {
            self.stop_playlist(key);
            return;
        };
        if pl.entries.is_empty() {
            self.stop_playlist(key);
            return;
        }
        let len = pl.entries.len();
        let shuffle = pl.shuffle;
        let entries = pl.entries.clone();
        let p = self.playing.get_mut(key).expect("geprüft");
        // Playlist wurde geändert: Reihenfolge neu.
        if p.order.len() != len {
            p.order = playlists::order(len, shuffle, seed(), None);
            p.pos = p.pos.min(len - 1);
        }
        let e = &entries[p.order[p.pos]];
        let secs = Duration::from_secs(e.seconds as u64);
        if p.paused {
            p.left = secs;
        } else {
            p.next_at = Instant::now() + secs;
        }
        let item = e.item;
        if !self.render_to(key, item) {
            // Eintrag fehlt oder Display weg: beim nächsten Takt weiter.
        }
        self.push_now_playing();
    }

    pub fn playlist_step(&mut self, key: &str, delta: i32) {
        let Some(p) = self.playing.get_mut(key) else {
            return;
        };
        let Some(pl) = self.playlists.get(p.playlist) else {
            self.stop_playlist(key);
            return;
        };
        let len = pl.entries.len();
        if len == 0 {
            self.stop_playlist(key);
            return;
        }
        if p.order.len() != len {
            p.order = playlists::order(len, pl.shuffle, seed(), None);
            p.pos = 0;
        } else {
            let next = p.pos as i64 + delta as i64;
            if next >= len as i64 {
                // Neue Runde; gemischt nie derselbe Eintrag zweimal hintereinander.
                let last = p.order[p.pos];
                p.order = playlists::order(len, pl.shuffle, seed(), Some(last));
                p.pos = 0;
            } else if next < 0 {
                p.pos = len - 1;
            } else {
                p.pos = next as usize;
            }
        }
        self.show_entry(key);
    }

    pub fn playlist_pause(&mut self, key: &str, pause: bool) {
        let Some(p) = self.playing.get_mut(key) else {
            return;
        };
        let now = Instant::now();
        if pause && !p.paused {
            p.left = p.next_at.saturating_duration_since(now);
            p.paused = true;
        } else if !pause && p.paused {
            p.next_at = now + p.left;
            p.paused = false;
        }
        self.push_now_playing();
    }

    pub fn stop_playlist(&mut self, key: &str) {
        self.playing.remove(key);
        if self.settings.display(key).playlist.is_some() {
            self.settings.display_mut(key).playlist = None;
            self.schedule_save();
        }
        self.push_playlists();
    }

    /// Ein einzelnes Bild auf `key` beendet die Playlist dort.
    pub(super) fn stop_playlist_for_single(&mut self, key: &str) {
        if self.playing.contains_key(key) {
            self.stop_playlist(key);
        }
    }

    pub(super) fn is_playing(&self, key: &str) -> bool {
        self.playing.contains_key(key)
    }

    /// Nach dem Start: gemerkte Playlist wieder abspielen. `true`, wenn eine läuft.
    pub(super) fn restore_playlist(&mut self, key: &str) -> bool {
        let Some(id) = self.settings.display(key).playlist else {
            return false;
        };
        if self.play_playlist(key, id).is_ok() {
            return true;
        }
        self.settings.display_mut(key).playlist = None;
        false
    }

    // ------------------------------------------------------------------ Playlists bearbeiten

    fn save_playlists(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if let Err(e) = self.playlists.save(&dir) {
            self.show_toast(e.to_string());
        }
    }

    pub(super) fn save_profiles(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if let Err(e) = self.profiles.save(&dir) {
            self.show_toast(e.to_string());
        }
    }

    pub(super) fn forget_item_in_playlists(&mut self, id: u64) {
        if self.playlists.forget_item(id) {
            self.save_playlists();
            self.push_playlists();
        }
    }

    fn pl_create(&mut self) {
        let id = self.playlists.create(&t("pl.default_name"));
        // Gewählte Kachel gleich übernehmen.
        if let Some(sel) = self.selected
            && let Some(p) = self.playlists.get_mut(id)
        {
            p.add(sel, DEFAULT_SECONDS);
        }
        self.pl_open = Some(id);
        self.save_playlists();
        self.push_playlists();
    }

    fn pl_edit(&mut self, f: impl FnOnce(&mut de_core::playlists::Playlist)) {
        let Some(id) = self.pl_open else { return };
        let Some(p) = self.playlists.get_mut(id) else {
            return;
        };
        f(p);
        self.save_playlists();
        // Laufende Wiedergaben mit geänderter Länge passen sich beim nächsten Wechsel an.
        self.push_playlists();
    }

    fn pl_play(&mut self) {
        let (Some(id), Some(key)) = (self.pl_open, self.current_key()) else {
            return;
        };
        match self.play_playlist(&key, id) {
            Ok(msg) => self.show_toast(msg),
            Err(e) => self.show_toast(e),
        }
    }

    // ------------------------------------------------------------------ Oberfläche

    pub(super) fn push_playlists(&mut self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Pl>();
        let running: std::collections::HashSet<u64> =
            self.playing.values().map(|p| p.playlist).collect();
        let lists: Vec<PlItem> = self
            .playlists
            .lists
            .iter()
            .map(|p| PlItem {
                id: p.id as i32,
                name: p.name.clone().into(),
                count: p.entries.len() as i32,
                playing: running.contains(&p.id),
            })
            .collect();
        g.set_lists(ModelRc::new(VecModel::from(lists)));
        if self
            .pl_open
            .is_some_and(|id| self.playlists.get(id).is_none())
        {
            self.pl_open = None;
        }
        g.set_open_id(self.pl_open.map_or(-1, |i| i as i32));
        if let Some(p) = self.pl_open.and_then(|id| self.playlists.get(id)) {
            g.set_open_name(p.name.clone().into());
            g.set_shuffle(p.shuffle);
            g.set_total(
                tf(
                    if p.entries.len() == 1 {
                        "pl.total_one"
                    } else {
                        "pl.total"
                    },
                    &[
                        ("n", &p.entries.len().to_string()),
                        ("time", &duration_text(p.total_seconds())),
                    ],
                )
                .into(),
            );
        }
        self.push_entries();
        self.push_now_playing();
    }

    fn push_entries(&self) {
        let Some(w) = &self.window else { return };
        let Some(p) = self.pl_open.and_then(|id| self.playlists.get(id)) else {
            w.global::<Pl>()
                .set_entries(ModelRc::new(VecModel::<PlEntry>::default()));
            return;
        };
        let current_idx = self.current_key().and_then(|k| {
            let pl = self.playing.get(&k)?;
            (pl.playlist == p.id).then(|| pl.order.get(pl.pos).copied())?
        });
        let entries: Vec<PlEntry> = p
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let item = self.library.get(e.item);
                let thumb = self.thumbs.get(&e.item);
                PlEntry {
                    title: item
                        .map(|it| self.shown_title(it))
                        .unwrap_or_else(|| format!("#{}", e.item))
                        .into(),
                    kind: item
                        .map(|it| {
                            let b = kind_badge(it.kind);
                            if b.is_empty() { t("pl.kind_image") } else { b }
                        })
                        .unwrap_or_default()
                        .into(),
                    thumb: thumb.map(|t| t.image.clone()).unwrap_or_default(),
                    has_thumb: thumb.is_some(),
                    missing: item.is_none() || self.missing.get(&e.item).copied().unwrap_or(false),
                    seconds: e.seconds as i32,
                    current: current_idx == Some(i),
                }
            })
            .collect();
        w.global::<Pl>()
            .set_entries(ModelRc::new(VecModel::from(entries)));
    }

    pub(super) fn push_now_playing(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Pl>();
        let np = self.current_key().and_then(|k| self.playing.get(&k));
        match np.and_then(|p| Some((p, self.playlists.get(p.playlist)?))) {
            Some((p, pl)) => {
                g.set_np_active(true);
                g.set_np_name(pl.name.clone().into());
                g.set_np_pos(format!("{}/{}", p.pos + 1, p.order.len().max(1)).into());
                g.set_np_paused(p.paused);
            }
            None => g.set_np_active(false),
        }
        self.push_entries();
    }

    pub(super) fn push_profiles(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Pr>();
        let list: Vec<PrItem> = self
            .profiles
            .list
            .iter()
            .map(|p| PrItem {
                name: p.name.clone().into(),
                at: p.at.clone().unwrap_or_default().into(),
                summary: profile_summary(p).into(),
            })
            .collect();
        g.set_list(ModelRc::new(VecModel::from(list)));
        g.set_autostart(self.autostart.unwrap_or(false));
        self.push_routines();
    }

    pub(super) fn push_virtual(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Vd>();
        let names: Vec<SharedString> = Catalog::builtin()
            .models()
            .iter()
            .map(|m| {
                format!(
                    "{} · {}×{}",
                    model_label(m),
                    m.visible.width,
                    m.visible.height
                )
                .into()
            })
            .collect();
        g.set_models(ModelRc::new(VecModel::from(names)));
        g.set_can_add(self.settings.virtual_list().len() < Settings::MAX_VIRTUAL);
    }

    // ------------------------------------------------------------------ Virtuelle Displays

    pub fn add_virtual(&mut self, model_id: &str) -> Result<String, String> {
        let mut list = self.settings.virtual_list();
        if list.len() >= Settings::MAX_VIRTUAL {
            return Err(t("vd.max"));
        }
        if Catalog::builtin().find(model_id).is_none() {
            return Err(t("vd.err.model"));
        }
        list.push(model_id.to_string());
        self.settings.virtual_displays = Some(list.clone());
        self.save_now();
        let _ = self.engine.send(Cmd::SetVirtual(list));
        self.push_virtual();
        Ok(t("vd.added"))
    }

    pub fn remove_virtual(&mut self, key: &str) {
        let mut list = self.settings.virtual_list();
        let keys = de_ui::backend::virtual_keys(&list);
        let Some(i) = keys.iter().position(|(k, _)| k == key) else {
            return;
        };
        list.remove(i);
        self.stop_playlist_for_single(key);
        self.settings.virtual_displays = Some(list.clone());
        self.save_now();
        let _ = self.engine.send(Cmd::SetVirtual(list));
        self.push_virtual();
    }

    // ------------------------------------------------------------------ Profile

    /// Was jedes bekannte Display gerade zeigt.
    fn capture(&self, name: &str) -> Profile {
        let mut displays = std::collections::BTreeMap::new();
        for d in &self.devices {
            let key = &d.info.key;
            let ds = self.settings.display(key);
            let playlist = self.playing.get(key).map(|p| p.playlist);
            let item = if playlist.is_some() {
                None
            } else {
                self.on_display.get(key).copied()
            };
            if playlist.is_none() && item.is_none() {
                continue;
            }
            displays.insert(
                key.clone(),
                ProfileDisplay {
                    item,
                    playlist,
                    brightness: Some(ds.brightness),
                },
            );
        }
        Profile {
            name: name.trim().to_string(),
            at: None,
            displays,
        }
    }

    pub fn save_profile(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(t("prof.err.name"));
        }
        let p = self.capture(name);
        if p.displays.is_empty() {
            return Err(t("prof.err.empty"));
        }
        let n = p.displays.len();
        self.profiles.put(p);
        self.save_profiles();
        if let Some(w) = &self.window {
            w.global::<Pr>().set_new_name("".into());
        }
        self.push_profiles();
        self.rebuild_tray_profiles();
        Ok(tf("prof.saved", &[("name", name), ("n", &n.to_string())]))
    }

    pub fn apply_profile(&mut self, i: usize) -> Result<String, String> {
        let p = self
            .profiles
            .list
            .get(i)
            .cloned()
            .ok_or(t("prof.err.unknown"))?;
        let shown = self.apply_profile_value(&p);
        Ok(tf(
            "prof.applied",
            &[("name", &p.name), ("n", &shown.to_string())],
        ))
    }

    /// Profil anwenden; Displays, die fehlen (oder ungeprüft ohne Zustimmung sind), bekommen
    /// es, sobald sie erscheinen. Ergebnis: Zahl der sofort bedienten Displays.
    pub(super) fn apply_profile_value(&mut self, p: &Profile) -> usize {
        let mut shown = 0;
        for (key, pd) in &p.displays {
            let present = self.can_show(key);
            if let Some(b) = pd.brightness {
                if present {
                    self.set_brightness_for(key, b);
                } else {
                    self.settings.display_mut(key).brightness = b;
                }
            }
            if let Some(pl) = pd.playlist.filter(|id| self.playlists.get(*id).is_some()) {
                if present {
                    if self.play_playlist(key, pl).is_ok() {
                        shown += 1;
                    }
                } else {
                    // Kommt das Display später, startet die Playlist dann.
                    self.settings.display_mut(key).playlist = Some(pl);
                    self.restored.remove(key);
                }
            } else if let Some(item) = pd.item.filter(|id| self.library.get(*id).is_some()) {
                if present {
                    self.stop_playlist_for_single(key);
                    if self.render_to(key, item) {
                        self.pending_show.insert(key.clone(), item);
                        shown += 1;
                    }
                } else {
                    let ds = self.settings.display_mut(key);
                    ds.playlist = None;
                    ds.last_item = Some(item);
                    self.restored.remove(key);
                }
            }
        }
        self.schedule_save();
        self.push_display_settings();
        shown
    }

    fn remove_profile(&mut self, i: usize) {
        if i < self.profiles.list.len() {
            self.profiles.list.remove(i);
            self.save_profiles();
            self.push_profiles();
            self.rebuild_tray_profiles();
            self.routine_check();
        }
    }

    fn set_profile_time(&mut self, i: usize, text: &str) {
        let Some(p) = self.profiles.list.get_mut(i) else {
            return;
        };
        let text = text.trim();
        if text.is_empty() {
            p.at = None;
        } else if let Some(m) = parse_time(text) {
            p.at = Some(format_time(m));
        } else {
            self.show_toast(t("prof.err.time"));
            self.push_profiles();
            return;
        }
        self.save_profiles();
        self.push_profiles();
    }

    pub fn profile_names(&self) -> Vec<String> {
        self.profiles.list.iter().map(|p| p.name.clone()).collect()
    }

    pub fn rebuild_tray_profiles(&self) {
        if let Some(tr) = &self.tray {
            tr.set_profiles(&self.profile_names());
        }
    }

    // ------------------------------------------------------------------ Autostart

    pub fn refresh_autostart(&mut self) {
        self.autostart = Some(de_ui::autostart::is_enabled());
        self.push_profiles();
    }

    pub fn set_autostart(&mut self, on: bool) -> Result<(), String> {
        let r = if on {
            std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|exe| de_ui::autostart::enable(&exe))
        } else {
            de_ui::autostart::disable()
        };
        let err = r.as_ref().err().cloned().unwrap_or_default();
        self.autostart = Some(de_ui::autostart::is_enabled());
        if let Some(w) = &self.window {
            w.global::<Pr>().set_autostart_error(if err.is_empty() {
                "".into()
            } else {
                tf("set.autostart_err", &[("err", &err)]).into()
            });
        }
        self.push_profiles();
        r
    }

    // ------------------------------------------------------------------ de.exe

    fn display_label(&self, key: &str) -> String {
        self.device(key)
            .and_then(|d| info_label(&d.info))
            .unwrap_or_else(|| key.to_string())
    }

    /// Display aus Nummer (wie in `de status`), Kennung oder Namensteil. Ohne Angabe: das
    /// im Fenster gewählte.
    fn resolve_display(&self, q: Option<&str>) -> Result<String, String> {
        let Some(q) = q.map(str::trim).filter(|q| !q.is_empty()) else {
            return self.current_key().ok_or_else(|| t("cli.err.no_display"));
        };
        if let Ok(n) = q.parse::<usize>() {
            return self
                .display_keys
                .get(n.wrapping_sub(1))
                .cloned()
                .ok_or_else(|| tf("cli.err.display", &[("q", q)]));
        }
        if self.display_keys.iter().any(|k| k == q) {
            return Ok(q.to_string());
        }
        let ql = q.to_lowercase();
        let hits: Vec<&String> = self
            .display_keys
            .iter()
            .filter(|k| self.display_label(k).to_lowercase().contains(&ql))
            .collect();
        match hits.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(tf("cli.err.display", &[("q", q)])),
            _ => Err(tf("cli.err.display_many", &[("q", q)])),
        }
    }

    /// Eintrag aus Nummer, Dateipfad (wird dann aufgenommen) oder Name.
    fn resolve_item(&mut self, q: &str) -> Result<u64, String> {
        let q = q.trim();
        if let Ok(id) = q.parse::<u64>()
            && self.library.get(id).is_some()
        {
            return Ok(id);
        }
        let p = std::path::Path::new(q);
        if p.exists() {
            if let Some(i) = self
                .library
                .items
                .iter()
                .find(|i| i.path == p && i.address.is_none())
            {
                return Ok(i.id);
            }
            return self
                .add_to_library(p)
                .ok_or_else(|| tf("cli.err.kind", &[("q", q)]));
        }
        let ql = q.to_lowercase();
        if let Some(i) = self
            .library
            .items
            .iter()
            .find(|i| i.title().to_lowercase() == ql)
        {
            return Ok(i.id);
        }
        let hits: Vec<u64> = self
            .library
            .items
            .iter()
            .filter(|i| i.title().to_lowercase().contains(&ql))
            .map(|i| i.id)
            .collect();
        match hits.as_slice() {
            [one] => Ok(*one),
            [] => Err(tf("cli.err.item", &[("q", q)])),
            _ => Err(tf("cli.err.item_many", &[("q", q)])),
        }
    }

    fn status(&self) -> Response {
        let mut lines = Vec::new();
        let mut data = Vec::new();
        for (i, key) in self.display_keys.iter().enumerate() {
            let Some(d) = self.device(key) else { continue };
            let ds = self.settings.display(key);
            let playing = self.playing.get(key).and_then(|p| {
                let pl = self.playlists.get(p.playlist)?;
                Some((pl.name.clone(), p.pos + 1, p.order.len(), p.paused))
            });
            let item = self
                .on_display
                .get(key)
                .and_then(|id| self.library.get(*id))
                .map(|i| self.shown_title(i));
            let what = match (&playing, &item) {
                (Some((n, pos, len, paused)), _) => tf(
                    if *paused {
                        "cli.playlist_paused"
                    } else {
                        "cli.playlist"
                    },
                    &[
                        ("name", n),
                        ("pos", &pos.to_string()),
                        ("len", &len.to_string()),
                    ],
                ),
                (None, Some(t_)) => tf("cli.showing", &[("title", t_)]),
                (None, None) => t("cli.nothing"),
            };
            let state = if d.info.is_virtual {
                t("display.virtual")
            } else if d.connected {
                t("display.connected")
            } else {
                t("display.ready")
            };
            lines.push(format!(
                "{}. {} ({state}) · {what} · {} %",
                i + 1,
                self.display_label(key),
                ds.brightness
            ));
            data.push(json!({
                "nr": i + 1,
                "key": key,
                "name": self.display_label(key),
                "virtual": d.info.is_virtual,
                "connected": d.connected,
                "brightness": ds.brightness,
                "item": self.on_display.get(key),
                "playlist": playing.as_ref().map(|p| &p.0),
            }));
        }
        if lines.is_empty() {
            lines.push(t("cli.err.no_display"));
        }
        Response::ok(lines.join("\n")).with_data(json!({ "displays": data }))
    }

    /// Bearbeitet eine Anfrage von `de.exe`.
    pub fn handle_request(&mut self, req: Request) -> Response {
        let r = match req {
            Request::Status => return self.status(),
            Request::Library => {
                let items: Vec<_> = self
                    .library
                    .items
                    .iter()
                    .map(|i| json!({"id": i.id, "title": i.title(), "kind": kind_badge(i.kind)}))
                    .collect();
                let text = self
                    .library
                    .items
                    .iter()
                    .map(|i| {
                        let b = kind_badge(i.kind);
                        format!(
                            "{:>4}  {:<8} {}",
                            i.id,
                            if b.is_empty() { t("cli.kind_image") } else { b },
                            i.title()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                return Response::ok(if text.is_empty() {
                    t("cli.empty")
                } else {
                    text
                })
                .with_data(json!({ "items": items }));
            }
            Request::Show { item, display } => (|| {
                let key = self.resolve_display(display.as_deref())?;
                let id = self.resolve_item(&item)?;
                self.stop_playlist_for_single(&key);
                if !self.render_to(&key, id) {
                    return Err(t("cli.err.no_display"));
                }
                self.pending_show.insert(key.clone(), id);
                self.last_attempt = Some((key.clone(), id));
                let title = self
                    .library
                    .get(id)
                    .map(|i| self.shown_title(i))
                    .unwrap_or_default();
                Ok(tf(
                    "cli.shown",
                    &[("title", &title), ("display", &self.display_label(&key))],
                ))
            })(),
            Request::Brightness { percent, display } => (|| {
                if percent > 100 {
                    return Err(t("cli.err.percent"));
                }
                let key = self.resolve_display(display.as_deref())?;
                self.set_brightness_for(&key, percent);
                Ok(tf(
                    "cli.brightness",
                    &[
                        ("display", &self.display_label(&key)),
                        ("p", &percent.to_string()),
                    ],
                ))
            })(),
            Request::Playlists => {
                let text = self
                    .playlists
                    .lists
                    .iter()
                    .map(|p| {
                        format!(
                            "{:>4}  {}  ({}, {})",
                            p.id,
                            p.name,
                            tf(
                                if p.entries.len() == 1 {
                                    "pl.entries_one"
                                } else {
                                    "pl.entries"
                                },
                                &[("n", &p.entries.len().to_string())]
                            ),
                            duration_text(p.total_seconds())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let data: Vec<_> = self
                    .playlists
                    .lists
                    .iter()
                    .map(|p| json!({"id": p.id, "name": p.name, "entries": p.entries.len(), "shuffle": p.shuffle}))
                    .collect();
                return Response::ok(if text.is_empty() {
                    t("cli.no_playlists")
                } else {
                    text
                })
                .with_data(json!({ "playlists": data }));
            }
            Request::PlaylistPlay { name, display } => (|| {
                let key = self.resolve_display(display.as_deref())?;
                let id = self
                    .playlists
                    .find(&name)
                    .map(|p| p.id)
                    .ok_or_else(|| tf("cli.err.playlist", &[("q", &name)]))?;
                self.play_playlist(&key, id)
            })(),
            Request::PlaylistControl { action, display } => (|| {
                let key = self.resolve_display(display.as_deref())?;
                if !self.is_playing(&key) {
                    return Err(tf(
                        "cli.err.not_playing",
                        &[("display", &self.display_label(&key))],
                    ));
                }
                match action {
                    PlayAction::Next => self.playlist_step(&key, 1),
                    PlayAction::Prev => self.playlist_step(&key, -1),
                    PlayAction::Pause => self.playlist_pause(&key, true),
                    PlayAction::Resume => self.playlist_pause(&key, false),
                    PlayAction::Stop => self.stop_playlist(&key),
                }
                Ok(t("cli.ok"))
            })(),
            Request::Profiles => {
                let text = self
                    .profiles
                    .list
                    .iter()
                    .map(|p| match &p.at {
                        Some(at) => format!("{}  ({}, {at})", p.name, profile_summary(p)),
                        None => format!("{}  ({})", p.name, profile_summary(p)),
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let data: Vec<_> = self
                    .profiles
                    .list
                    .iter()
                    .map(|p| json!({"name": p.name, "at": p.at, "displays": p.displays.len()}))
                    .collect();
                return Response::ok(if text.is_empty() {
                    t("cli.no_profiles")
                } else {
                    text
                })
                .with_data(json!({ "profiles": data }));
            }
            Request::ProfileApply { name } => match self.profiles.find(&name) {
                Some(i) => self.apply_profile(i),
                None => Err(tf("cli.err.profile", &[("q", &name)])),
            },
            Request::ProfileSave { name } => self.save_profile(&name),
            Request::Autostart { enable } => match enable {
                None => {
                    self.refresh_autostart();
                    Ok(t(if self.autostart == Some(true) {
                        "cli.autostart_on"
                    } else {
                        "cli.autostart_off"
                    }))
                }
                Some(on) => self.set_autostart(on).map(|_| {
                    t(if on {
                        "cli.autostart_on"
                    } else {
                        "cli.autostart_off"
                    })
                }),
            },
            Request::Open { page } => {
                self.open_window();
                if let Some(p) = page {
                    self.open_page(&p);
                }
                Ok(t("cli.ok"))
            }
        };
        match r {
            Ok(text) => Response::ok(text),
            Err(text) => Response::err(text),
        }
    }
}

/// Verbindet die Rückrufe von Playlists, Profilen und virtuellen Displays.
pub fn wire(w: &AppWindow) {
    let pl = w.global::<Pl>();
    pl.on_create(|| {
        with_app(|a| a.pl_create());
    });
    pl.on_open(|id| {
        with_app(|a| {
            a.pl_open = Some(id as u64);
            a.push_playlists();
        });
    });
    pl.on_close(|| {
        with_app(|a| {
            a.pl_open = None;
            a.push_playlists();
        });
    });
    pl.on_rename(|name| {
        with_app(|a| {
            let n = name.trim().to_string();
            if !n.is_empty() {
                a.pl_edit(|p| p.name = n);
            }
        });
    });
    pl.on_remove(|| {
        with_app(|a| {
            let Some(id) = a.pl_open else { return };
            let keys: Vec<String> = a
                .playing
                .iter()
                .filter(|(_, p)| p.playlist == id)
                .map(|(k, _)| k.clone())
                .collect();
            for k in keys {
                a.stop_playlist(&k);
            }
            a.playlists.remove(id);
            a.pl_open = None;
            a.save_playlists();
            a.push_playlists();
        });
    });
    pl.on_add_selected(|| {
        with_app(|a| {
            let Some(sel) = a.selected else { return };
            a.pl_edit(|p| p.add(sel, DEFAULT_SECONDS));
        });
    });
    pl.on_remove_entry(|i| {
        with_app(|a| {
            a.pl_edit(|p| {
                if (i as usize) < p.entries.len() {
                    p.entries.remove(i as usize);
                }
            })
        });
    });
    pl.on_move_entry(|i, d| {
        with_app(|a| {
            a.pl_edit(|p| {
                p.move_entry(i as usize, d);
            })
        });
    });
    pl.on_seconds_changed(|i, s| {
        with_app(|a| {
            a.pl_edit(|p| {
                if let Some(e) = p.entries.get_mut(i as usize) {
                    e.seconds = (s.max(0) as u32).clamp(MIN_SECONDS, MAX_SECONDS);
                }
            })
        });
    });
    pl.on_shuffle_changed(|v| {
        with_app(|a| a.pl_edit(|p| p.shuffle = v));
    });
    pl.on_play(|| {
        with_app(|a| a.pl_play());
    });
    pl.on_prev(|| {
        with_app(|a| {
            if let Some(k) = a.current_key() {
                a.playlist_step(&k, -1);
            }
        });
    });
    pl.on_next(|| {
        with_app(|a| {
            if let Some(k) = a.current_key() {
                a.playlist_step(&k, 1);
            }
        });
    });
    pl.on_pause_toggle(|| {
        with_app(|a| {
            if let Some(k) = a.current_key() {
                let paused = a.playing.get(&k).is_some_and(|p| p.paused);
                a.playlist_pause(&k, !paused);
            }
        });
    });
    pl.on_stop(|| {
        with_app(|a| {
            if let Some(k) = a.current_key() {
                a.stop_playlist(&k);
            }
        });
    });

    let pr = w.global::<Pr>();
    pr.on_save(|name| {
        with_app(|a| {
            let r = a.save_profile(&name);
            a.show_toast(r.unwrap_or_else(|e| e));
        });
    });
    pr.on_apply(|i| {
        with_app(|a| {
            let r = a.apply_profile(i.max(0) as usize);
            a.show_toast(r.unwrap_or_else(|e| e));
        });
    });
    pr.on_remove(|i| {
        with_app(|a| a.remove_profile(i.max(0) as usize));
    });
    pr.on_set_time(|i, text| {
        with_app(|a| a.set_profile_time(i.max(0) as usize, &text));
    });
    pr.on_autostart_changed(|on| {
        with_app(|a| {
            let _ = a.set_autostart(on);
        });
    });

    let vd = w.global::<Vd>();
    vd.on_add(|i| {
        with_app(|a| {
            let id = Catalog::builtin()
                .models()
                .get(i.max(0) as usize)
                .map(|m| m.id.clone());
            if let Some(id) = id {
                let r = a.add_virtual(&id);
                a.show_toast(r.unwrap_or_else(|e| e));
            }
        });
    });
    vd.on_remove(|key| {
        with_app(|a| a.remove_virtual(&key));
    });
}
