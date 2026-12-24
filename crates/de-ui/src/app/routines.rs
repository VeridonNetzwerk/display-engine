// SPDX-License-Identifier: GPL-3.0-or-later
//! Routinen: Ein Profil gilt automatisch, solange eine Bedingung erfüllt ist (Zeitfenster an
//! bestimmten Wochentagen oder ein laufendes Programm). Danach kommt zurück, was vorher lief.
//!
//! Durchdacht für den Alltag:
//! - Geprüft wird alle paar Sekunden; Programme nur, wenn eine Routine sie braucht.
//! - Programm-Routinen gehen vor Zeit-Routinen, sonst gilt die Reihenfolge der Liste.
//! - Angewendet wird nur beim Wechsel. Ändert man währenddessen selbst etwas, bleibt das so;
//!   am Ende wird nur zurückgestellt, wo noch der Inhalt der Routine läuft.
//! - Was vorher lief, steht in den Einstellungen, damit es auch nach einem Neustart
//!   zurückkommt.
//! - Ungeprüfte Displays ohne Zustimmung bekommen nichts gesendet (wie beim Start).

use super::*;
use crate::{Ro, RoItem};
use de_core::profiles::{Profile, ProfileDisplay, format_time, parse_time};
use de_core::routines::{self, EVERY_DAY, Routine, Trigger, When, normalize_exe};
use std::time::Instant;

/// So oft wird geprüft.
const CHECK_EVERY: Duration = Duration::from_secs(5);

/// Wochentage als Text: „täglich“, „Mo–Fr“, „Sa, So“ …
fn days_text(days: u8) -> String {
    let days = days & EVERY_DAY;
    if days == EVERY_DAY {
        return t("rt.every_day");
    }
    if days == 0b001_1111 {
        return t("rt.weekdays");
    }
    if days == 0b110_0000 {
        return t("rt.weekend");
    }
    (0..7)
        .filter(|i| days & (1 << i) != 0)
        .map(|i| t(&format!("rt.d{i}")))
        .collect::<Vec<_>>()
        .join(", ")
}

fn when_text(r: &Routine) -> String {
    match &r.trigger {
        Trigger::Time { from, to, days } => {
            let range = if from == to {
                t("rt.all_day")
            } else {
                format!("{from}–{to}")
            };
            format!("{} · {range}", days_text(*days))
        }
        Trigger::Program { exe } => tf("rt.while_running", &[("exe", &normalize_exe(exe))]),
        Trigger::Music => t("rt.while_music"),
    }
}

/// Programme mit offenem Fenster (Dateinamen, klein, ohne doppelte).
fn running_programs() -> Vec<String> {
    let mut v: Vec<String> = de_media::window::list_windows()
        .into_iter()
        .map(|w| normalize_exe(&w.exe))
        .filter(|e| !e.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Läuft Musik? Kurze Pausen zwischen zwei Stücken zählen noch dazu.
fn music_playing() -> bool {
    use std::sync::Mutex;
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if de_sensors::media::current().playing {
        *last = Some(Instant::now());
    }
    last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(20))
}

/// Läuft auf dem Display noch, was die Routine gesetzt hat?
fn still_routine_content(now: &DisplaySettingsView, set: &ProfileDisplay) -> bool {
    if set.playlist.is_some() {
        now.playlist == set.playlist
    } else if set.item.is_some() {
        now.playlist.is_none() && now.item == set.item
    } else {
        true
    }
}

/// Was ein Display laut Einstellungen gerade zeigt.
#[derive(Debug, Clone, PartialEq)]
struct DisplaySettingsView {
    item: Option<u64>,
    playlist: Option<u64>,
    brightness: u8,
}

/// Was beim Ende einer Routine für ein Display zurückgestellt wird (`None`: nichts).
fn restore_plan(
    now: &DisplaySettingsView,
    before: &ProfileDisplay,
    set: Option<&ProfileDisplay>,
) -> Option<ProfileDisplay> {
    let content_ours = set.is_none_or(|s| still_routine_content(now, s));
    let bright_ours = set.is_none_or(|s| s.brightness.is_none_or(|b| b == now.brightness));
    let mut out = ProfileDisplay::default();
    if content_ours {
        out.playlist = before.playlist;
        out.item = if before.playlist.is_some() {
            None
        } else {
            before.item
        };
    }
    if bright_ours && set.is_some_and(|s| s.brightness.is_some()) {
        out.brightness = before.brightness;
    }
    (out != ProfileDisplay::default()).then_some(out)
}

impl App {
    /// Darf dieses Display automatisch etwas bekommen? (Wie beim Start: ungeprüfte Geräte
    /// nur mit Zustimmung.)
    pub(super) fn can_show(&self, key: &str) -> bool {
        self.device(key).is_some_and(|d| {
            d.info.model.as_ref().is_some_and(|m| {
                m.status != Status::Ungeprueft || d.has_consent || d.info.is_virtual
            })
        })
    }

    fn display_view(&self, key: &str) -> DisplaySettingsView {
        let ds = self.settings.display(key);
        DisplaySettingsView {
            item: ds.last_item,
            playlist: ds.playlist,
            brightness: ds.brightness,
        }
    }

    /// Aus dem Sekundentakt: höchstens alle `CHECK_EVERY` prüfen.
    pub(super) fn routine_tick(&mut self) {
        if self.routine_busy
            || self
                .routine_checked
                .is_some_and(|t| t.elapsed() < CHECK_EVERY)
        {
            return;
        }
        self.routine_check();
    }

    /// Jetzt prüfen (z. B. nach einer Änderung in der Liste).
    pub(super) fn routine_check(&mut self) {
        self.routine_checked = Some(Instant::now());
        if !routines::needs_programs(&self.profiles.routines) {
            self.routine_eval(Vec::new());
            return;
        }
        self.routine_busy = true;
        std::thread::spawn(|| {
            let running = running_programs();
            post(move |a| {
                a.routine_busy = false;
                a.routine_eval(running);
            });
        });
    }

    fn routine_eval(&mut self, running: Vec<String>) {
        let c = de_theme::clock::now();
        let w = When::from_sunday_first(c.hour as u32 * 60 + c.minute as u32, c.weekday);
        let music = routines::needs_music(&self.profiles.routines) && music_playing();
        let want = routines::active(&self.profiles.routines, &self.profiles, w, &running, music)
            .map(|i| self.profiles.routines[i].name.clone());
        let have = self.settings.routine_state.as_ref().map(|s| s.name.clone());
        if want == have {
            return;
        }
        match want {
            Some(name) => self.routine_start(&name),
            None => self.routine_end(),
        }
        self.push_routines();
    }

    fn routine_profile(&self, routine: &str) -> Option<Profile> {
        let r = self.profiles.routines.iter().find(|r| r.name == routine)?;
        let i = self.profiles.find(&r.profile)?;
        Some(self.profiles.list[i].clone())
    }

    /// Routine beginnt (oder löst eine andere ab).
    fn routine_start(&mut self, name: &str) {
        let Some(p) = self.routine_profile(name) else {
            return;
        };
        let mut state = self.settings.routine_state.take().unwrap_or_default();
        // Wechsel: Displays, die die neue Routine nicht betrifft, bekommen ihren alten
        // Inhalt zurück.
        if !state.name.is_empty() {
            let old = self.routine_profile(&state.name);
            let gone: Vec<String> = state
                .before
                .keys()
                .filter(|k| !p.displays.contains_key(*k))
                .cloned()
                .collect();
            for key in gone {
                if let Some(before) = state.before.remove(&key) {
                    let set = old.as_ref().and_then(|o| o.displays.get(&key)).cloned();
                    self.routine_restore(&key, &before, set.as_ref());
                }
            }
        }
        for key in p.displays.keys() {
            if !state.before.contains_key(key) {
                let v = self.display_view(key);
                state.before.insert(
                    key.clone(),
                    ProfileDisplay {
                        item: if v.playlist.is_some() { None } else { v.item },
                        playlist: v.playlist,
                        brightness: Some(v.brightness),
                    },
                );
            }
        }
        state.name = name.to_string();
        self.settings.routine_state = Some(state);
        self.apply_profile_value(&p);
        self.schedule_save();
        self.show_toast(tf("rt.started", &[("name", name), ("profile", &p.name)]));
    }

    /// Keine Routine gilt mehr: vorherigen Inhalt zurück.
    fn routine_end(&mut self) {
        let Some(state) = self.settings.routine_state.take() else {
            return;
        };
        let p = self.routine_profile(&state.name);
        for (key, before) in &state.before {
            let set = p.as_ref().and_then(|p| p.displays.get(key)).cloned();
            self.routine_restore(key, before, set.as_ref());
        }
        self.schedule_save();
        self.show_toast(tf("rt.ended", &[("name", &state.name)]));
    }

    fn routine_restore(
        &mut self,
        key: &str,
        before: &ProfileDisplay,
        set: Option<&ProfileDisplay>,
    ) {
        let now = self.display_view(key);
        if let Some(pd) = restore_plan(&now, before, set) {
            let mut displays = std::collections::BTreeMap::new();
            displays.insert(key.to_string(), pd);
            self.apply_profile_value(&Profile {
                name: String::new(),
                at: None,
                displays,
            });
        }
    }

    // ------------------------------------------------------------------ Liste bearbeiten

    pub(super) fn push_routines(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Ro>();
        let active = self
            .settings
            .routine_state
            .as_ref()
            .map(|s| s.name.as_str());
        let list: Vec<RoItem> = self
            .profiles
            .routines
            .iter()
            .map(|r| RoItem {
                name: r.name.clone().into(),
                when: when_text(r).into(),
                profile: r.profile.clone().into(),
                enabled: r.enabled,
                active: active == Some(r.name.as_str()),
                broken: !r.valid(&self.profiles),
            })
            .collect();
        g.set_list(ModelRc::new(VecModel::from(list)));
        let names: Vec<SharedString> = self
            .profiles
            .list
            .iter()
            .map(|p| p.name.clone().into())
            .collect();
        if !names.iter().any(|n| *n == g.get_new_profile()) {
            g.set_new_profile(names.first().cloned().unwrap_or_default());
        }
        g.set_profiles(ModelRc::new(VecModel::from(names)));
    }

    fn routine_add(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Ro>();
        let name = g.get_new_name().trim().to_string();
        let profile = g.get_new_profile().to_string();
        let err = |k: &str| g.set_error(t(k).into());
        if name.is_empty() {
            return err("rt.err.name");
        }
        if self
            .profiles
            .routines
            .iter()
            .any(|r| r.name.to_lowercase() == name.to_lowercase())
        {
            return err("rt.err.exists");
        }
        if self.profiles.find(&profile).is_none() {
            return err("rt.err.profile");
        }
        let trigger = if g.get_new_kind() == 2 {
            Trigger::Music
        } else if g.get_new_kind() == 1 {
            let exe = normalize_exe(&g.get_new_exe());
            if exe.is_empty() {
                return err("rt.err.exe");
            }
            Trigger::Program { exe }
        } else {
            let (Some(from), Some(to)) =
                (parse_time(&g.get_new_from()), parse_time(&g.get_new_to()))
            else {
                return err("rt.err.time");
            };
            let days = (g.get_new_days().clamp(0, 127) as u8) & EVERY_DAY;
            if days == 0 {
                return err("rt.err.days");
            }
            Trigger::Time {
                from: format_time(from),
                to: format_time(to),
                days,
            }
        };
        self.profiles.routines.push(Routine {
            name,
            enabled: true,
            profile,
            trigger,
        });
        g.set_error("".into());
        g.set_new_name("".into());
        g.set_new_exe("".into());
        self.routines_changed();
    }

    fn routines_changed(&mut self) {
        self.save_profiles();
        self.push_routines();
        self.routine_check();
    }

    fn routine_set_enabled(&mut self, i: usize, on: bool) {
        if let Some(r) = self.profiles.routines.get_mut(i) {
            r.enabled = on;
            self.routines_changed();
        }
    }

    fn routine_remove(&mut self, i: usize) {
        if i < self.profiles.routines.len() {
            self.profiles.routines.remove(i);
            self.routines_changed();
        }
    }

    fn routine_move_up(&mut self, i: usize) {
        if i > 0 && i < self.profiles.routines.len() {
            self.profiles.routines.swap(i - 1, i);
            self.routines_changed();
        }
    }

    fn routine_refresh_programs(&mut self) {
        std::thread::spawn(|| {
            let mut v = running_programs();
            // Eigene und System-Fenster sind keine sinnvolle Wahl.
            v.retain(|e| {
                !matches!(
                    e.as_str(),
                    "display-engine.exe"
                        | "explorer.exe"
                        | "applicationframehost.exe"
                        | "textinputhost.exe"
                )
            });
            post(move |a| {
                if let Some(w) = &a.window {
                    let list: Vec<SharedString> = std::iter::once(t("rt.pick_program"))
                        .chain(v)
                        .map(Into::into)
                        .collect();
                    w.global::<Ro>()
                        .set_programs(ModelRc::new(VecModel::from(list)));
                }
            });
        });
    }
}

pub(super) fn wire(w: &AppWindow) {
    let g = w.global::<Ro>();
    g.on_add(|| {
        with_app(|a| a.routine_add());
    });
    g.on_set_enabled(|i, on| {
        with_app(|a| a.routine_set_enabled(i.max(0) as usize, on));
    });
    g.on_remove(|i| {
        with_app(|a| a.routine_remove(i.max(0) as usize));
    });
    g.on_move_up(|i| {
        with_app(|a| a.routine_move_up(i.max(0) as usize));
    });
    g.on_refresh_programs(|| {
        with_app(|a| a.routine_refresh_programs());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(item: Option<u64>, playlist: Option<u64>, b: u8) -> DisplaySettingsView {
        DisplaySettingsView {
            item,
            playlist,
            brightness: b,
        }
    }

    fn pd(item: Option<u64>, playlist: Option<u64>, b: Option<u8>) -> ProfileDisplay {
        ProfileDisplay {
            item,
            playlist,
            brightness: b,
        }
    }

    #[test]
    fn restores_when_routine_content_is_still_shown() {
        let before = pd(Some(1), None, Some(80));
        let set = pd(Some(7), None, Some(20));
        assert_eq!(
            restore_plan(&view(Some(7), None, 20), &before, Some(&set)),
            Some(pd(Some(1), None, Some(80)))
        );
        // vorher lief eine Playlist
        let before = pd(None, Some(3), Some(80));
        assert_eq!(
            restore_plan(&view(Some(7), None, 20), &before, Some(&set)),
            Some(pd(None, Some(3), Some(80)))
        );
    }

    #[test]
    fn manual_changes_are_kept() {
        let before = pd(Some(1), None, Some(80));
        let set = pd(Some(7), None, Some(20));
        // Nutzer hat etwas anderes gewählt und die Helligkeit geändert: nichts zurückstellen.
        assert_eq!(
            restore_plan(&view(Some(9), None, 55), &before, Some(&set)),
            None
        );
        // Nur die Helligkeit selbst geändert: Inhalt zurück, Helligkeit bleibt.
        assert_eq!(
            restore_plan(&view(Some(7), None, 55), &before, Some(&set)),
            Some(pd(Some(1), None, None))
        );
        // Routine-Playlist läuft nicht mehr
        let set = pd(None, Some(4), None);
        assert_eq!(
            restore_plan(&view(Some(7), None, 80), &before, Some(&set)),
            None
        );
    }

    #[test]
    fn brightness_untouched_if_routine_did_not_set_it() {
        let before = pd(Some(1), None, Some(80));
        let set = pd(Some(7), None, None);
        assert_eq!(
            restore_plan(&view(Some(7), None, 30), &before, Some(&set)),
            Some(pd(Some(1), None, None))
        );
    }

    #[test]
    fn empty_display_before_leaves_content() {
        let before = pd(None, None, Some(80));
        let set = pd(Some(7), None, Some(80));
        assert_eq!(
            restore_plan(&view(Some(7), None, 80), &before, Some(&set)),
            Some(pd(None, None, Some(80)))
        );
        let set = pd(Some(7), None, None);
        assert_eq!(
            restore_plan(&view(Some(7), None, 80), &before, Some(&set)),
            None
        );
    }

    #[test]
    fn day_texts() {
        assert_eq!(days_text(EVERY_DAY), t("rt.every_day"));
        assert_eq!(days_text(0b001_1111), t("rt.weekdays"));
        assert_eq!(
            days_text(0b000_0101),
            format!("{}, {}", t("rt.d0"), t("rt.d2"))
        );
    }
}
