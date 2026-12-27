// SPDX-License-Identifier: GPL-3.0-or-later
//! Mehrere Displays: Profile, virtuelle Displays, Autostart und die
//! Befehle von `de.exe`.

use super::*;
use crate::{Pr, PrItem, Vd};
use de_core::ipc::{Request, Response};
use de_core::profiles::{Profile, ProfileDisplay, format_time, parse_time};
use de_devices::catalog::Catalog;
use serde_json::json;
use slint::TimerMode;

/// Auftragsnummer für Bilder, die nur ans Display gehen (nicht in die Vorschau).
const BACKGROUND_SEQ: u64 = u64::MAX;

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

impl App {
    // ------------------------------------------------------------------ Takt

    /// Startet den Sekundentakt für zeitgesteuerte Profile.
    pub fn start_player(&mut self) {
        self.player_timer
            .start(TimerMode::Repeated, Duration::from_secs(1), || {
                with_app(|a| a.player_tick());
            });
    }

    fn player_tick(&mut self) {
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

    pub(super) fn save_profiles(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if let Err(e) = self.profiles.save(&dir) {
            self.show_toast(e.to_string());
        }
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
            let item = self.on_display.get(key).copied();
            if item.is_none() {
                continue;
            }
            displays.insert(
                key.clone(),
                ProfileDisplay {
                    item,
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
            if let Some(item) = pd.item.filter(|id| self.library.get(*id).is_some()) {
                if present {
                    if self.render_to(key, item) {
                        self.pending_show.insert(key.clone(), item);
                        shown += 1;
                    }
                } else {
                    let ds = self.settings.display_mut(key);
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
            let item = self
                .on_display
                .get(key)
                .and_then(|id| self.library.get(*id))
                .map(|i| self.shown_title(i));
            let what = match &item {
                Some(t_) => tf("cli.showing", &[("title", t_)]),
                None => t("cli.nothing"),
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

/// Verbindet die Rückrufe von Profilen und virtuellen Displays.
pub fn wire(w: &AppWindow) {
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
