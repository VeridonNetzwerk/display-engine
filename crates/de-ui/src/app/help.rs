// SPDX-License-Identifier: GPL-3.0-or-later
//! Testassistent für Geräte, Rundgang beim ersten Start und eingebaute Hilfe.

use super::*;
use crate::{Hp, Ta};
use de_core::report::{Answer, DeviceReport};
use de_devices::catalog::Family;

/// GitHub-Projekt für Meldungen. Beim Bauen überschreibbar mit `DE_ISSUE_REPO=https://github.com/…`;
/// ein leerer Wert schaltet „Auf GitHub melden“ ab.
pub const ISSUE_REPO: Option<&str> = match option_env!("DE_ISSUE_REPO") {
    Some(r) if r.is_empty() => None,
    Some(r) => Some(r),
    None => Some("https://github.com/VeridonNetzwerk/display-engine"),
};

/// Fragen des Assistenten: Kurzname, Anzahl Antworten. Antwort 0 heißt immer „richtig“.
const STEPS: [(&str, usize); 4] = [("colors", 4), ("tone", 3), ("ruler", 5), ("light", 3)];

/// Themen der Hilfe (Schlüssel `help.<name>.title` und `help.<name>.text`).
const TOPICS: [&str; 8] = [
    "start",
    "library",
    "displays",
    "playlists",
    "editor",
    "converter",
    "devices",
    "cli",
];

/// Schritte des Rundgangs; außer `welcome` zeigt jeder auf ein Element (siehe app.slint).
const TOUR: [&str; 13] = [
    "welcome", "picker", "tabs", "search", "tiles", "add", "editor", "props", "show", "discover",
    "devices", "settings", "help",
];

pub struct Assist {
    key: String,
    step: usize,
    total: usize,
    picks: Vec<Option<usize>>,
    note: String,
    saved: Option<PathBuf>,
    prev_brightness: u8,
    prev_playlist: Option<u64>,
    prev_item: Option<u64>,
    preview: Option<image::RgbaImage>,
    /// Eigener Farbausgleich vor dem Test (zum Zurücksetzen beim Abbrechen).
    prev_color: Option<de_core::settings::ColorCorrection>,
}

fn reports_dir() -> Option<PathBuf> {
    crate::editor::themes_dir().and_then(|t| t.parent().map(|p| p.join("Berichte")))
}

/// Öffnet eine Adresse oder einen Ordner mit dem Standardprogramm von Windows.
#[cfg(windows)]
pub(crate) fn open_external(target: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    // SAFETY: gültige, nullterminierte Zeichenketten; Rückgabe wird nur geprüft.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(not(windows))]
pub(crate) fn open_external(_target: &str) {}

fn family_name(f: Family) -> &'static str {
    match f {
        Family::TurzxUsb => "turzx_usb",
        Family::TuringRevA => "turing_rev_a",
        Family::TuringRevB => "turing_rev_b",
        Family::TuringRevC => "turing_rev_c",
        Family::TuringRevD => "turing_rev_d",
        Family::WeactA => "weact_a",
        Family::WeactB => "weact_b",
        Family::ThermalrightBulk => "thermalright_bulk",
    }
}

impl App {
    // ------------------------------------------------------------------ Testassistent

    pub(super) fn assist_start(&mut self, key: &str) {
        let Some(d) = self.device(key) else { return };
        let Some(model) = d.info.model.clone() else {
            return;
        };
        if self.assist.is_some() {
            self.assist_close();
        }
        // Ohne Helligkeitsbefehl (Thermalright) fällt der letzte Schritt weg.
        let total = if model.family == Family::ThermalrightBulk {
            3
        } else {
            4
        };
        let ds = self.settings.display(key);
        self.assist = Some(Assist {
            key: key.to_string(),
            step: 0,
            total,
            picks: vec![None; total],
            note: String::new(),
            saved: None,
            prev_brightness: ds.brightness,
            prev_playlist: ds.playlist,
            prev_item: ds.last_item,
            preview: None,
            prev_color: ds.color,
        });
        self.push_assist();
    }

    fn assist_show_step(&mut self) {
        let Some(a) = &self.assist else { return };
        let (key, step) = (a.key.clone(), a.step);
        let name = step.checked_sub(1).and_then(|i| STEPS.get(i)).map(|s| s.0);
        let preview = match name {
            Some("colors") => self.test_pattern(&key, 1),
            Some("tone") => {
                self.push_tone();
                self.test_pattern(&key, 14)
                    .map(|img| self.visible_part(&key, img))
            }
            // Vorschau nur des sichtbaren Bereichs: So soll es auf dem Display aussehen.
            Some("ruler") => self.test_pattern(&key, 0).map(|img| {
                match self.device(&key).and_then(|d| d.info.model.clone()) {
                    Some(m) => {
                        let rot = self.display_rotation(&key);
                        let v = de_render::visible_in_design(m.visible, m.framebuffer, rot);
                        image::imageops::crop_imm(&img, v.x, v.y, v.width, v.height).to_image()
                    }
                    None => img,
                }
            }),
            Some("light") => {
                self.assist_light(false);
                None
            }
            _ => None,
        };
        if let Some(a) = &mut self.assist {
            a.preview = preview;
        }
    }

    pub(super) fn assist_light(&mut self, high: bool) {
        let Some(a) = &self.assist else { return };
        let _ = self.engine.send(Cmd::Brightness {
            key: a.key.clone(),
            percent: if high { 100 } else { 15 },
        });
        if let Some(w) = &self.window {
            w.global::<Ta>().set_light_high(high);
        }
    }

    fn assist_next(&mut self) {
        let Some(a) = &mut self.assist else { return };
        if a.step >= 1 && a.step <= a.total && a.picks[a.step - 1].is_none() {
            return;
        }
        if a.step <= a.total {
            a.step += 1;
        }
        let finished = a.step > a.total;
        if finished {
            // Vorheriger Zustand zurück, bevor der Bericht entsteht.
            self.assist_restore();
        } else {
            self.assist_show_step();
        }
        self.push_assist();
    }

    fn assist_back(&mut self) {
        let Some(a) = &mut self.assist else { return };
        if a.step > 1 && a.step <= a.total {
            a.step -= 1;
            self.assist_show_step();
        }
        self.push_assist();
    }

    fn assist_choose(&mut self, i: usize) {
        if let Some(a) = &mut self.assist
            && a.step >= 1
            && a.step <= a.total
        {
            a.picks[a.step - 1] = Some(i);
        }
        self.push_assist();
    }

    /// Stellt Helligkeit und Inhalt von vor dem Test wieder her.
    fn assist_restore(&mut self) {
        let Some(a) = &self.assist else { return };
        let (key, b, pl, item) = (
            a.key.clone(),
            a.prev_brightness,
            a.prev_playlist,
            a.prev_item,
        );
        let _ = self.engine.send(Cmd::Brightness {
            key: key.clone(),
            percent: b,
        });
        self.restore_content(&key, pl, item);
    }

    /// Zeigt wieder, was vor einem Testbild auf dem Display lief.
    pub(super) fn restore_content(&mut self, key: &str, playlist: Option<u64>, item: Option<u64>) {
        if let Some(id) = playlist
            && self.play_playlist(key, id).is_ok()
        {
            return;
        }
        if let Some(id) = item {
            self.render_to(key, id);
        }
    }

    pub(super) fn assist_close(&mut self) {
        if let Some(a) = &self.assist
            && a.step <= a.total
            && a.step >= 1
        {
            // Abgebrochen: auch die Farben von vorher.
            let (key, c) = (a.key.clone(), a.prev_color);
            self.settings.display_mut(&key).color = c;
            self.schedule_save();
            self.send_color(&key);
            self.push_color();
            self.assist_restore();
        }
        self.assist = None;
        self.push_assist();
    }

    /// Sichtbarer Ausschnitt eines Testbilds (für die Vorschau im Fenster).
    fn visible_part(&self, key: &str, img: image::RgbaImage) -> image::RgbaImage {
        match self.device(key).and_then(|d| d.info.model.clone()) {
            Some(m) => {
                let rot = self.display_rotation(key);
                let v = de_render::visible_in_design(m.visible, m.framebuffer, rot);
                image::imageops::crop_imm(&img, v.x, v.y, v.width, v.height).to_image()
            }
            None => img,
        }
    }

    /// Farbregler des Assistenten auf die Werte des Displays setzen.
    fn push_tone(&self) {
        let (Some(a), Some(w)) = (&self.assist, &self.window) else {
            return;
        };
        let model = self.model_id_of(&a.key);
        let c = self.settings.color_for(&a.key, model.as_deref());
        let g = w.global::<Ta>();
        g.set_warmth(c.warmth as f32);
        g.set_red_hue(c.red_hue as f32);
        g.set_saturation(c.saturation as f32);
    }

    /// Farbregler im Assistenten geändert: sofort auf das Display.
    fn assist_tone(&mut self) {
        let (Some(a), Some(w)) = (&self.assist, &self.window) else {
            return;
        };
        let key = a.key.clone();
        let g = w.global::<Ta>();
        let p = |v: f32| v.round().clamp(0.0, 200.0) as u16;
        let model = self.model_id_of(&key);
        let mut c = self.settings.color_for(&key, model.as_deref());
        c.warmth = p(g.get_warmth());
        c.red_hue = p(g.get_red_hue());
        c.saturation = p(g.get_saturation());
        self.settings.display_mut(&key).color = Some(c.clamped());
        self.schedule_save();
        self.send_color(&key);
        self.push_color();
    }

    fn question(step: usize) -> (String, String, Vec<SharedString>) {
        let (name, n) = STEPS[step - 1];
        let opts = (0..n)
            .map(|i| SharedString::from(t(&format!("ta.{name}.o{i}"))))
            .collect();
        (
            t(&format!("ta.{name}.q")),
            t(&format!("ta.{name}.hint")),
            opts,
        )
    }

    pub(super) fn assist_report(&self) -> Option<DeviceReport> {
        let a = self.assist.as_ref()?;
        let d = self.device(&a.key)?;
        let m = d.info.model.as_ref()?;
        let answers = (1..=a.total)
            .filter_map(|s| {
                let pick = a.picks[s - 1]?;
                let (q, _, opts) = Self::question(s);
                let mut answer = opts[pick].to_string();
                if STEPS[s - 1].0 == "tone" {
                    let model = self.model_id_of(&a.key);
                    let c = self.settings.color_for(&a.key, model.as_deref());
                    answer.push_str(&format!(
                        " (warmth {}, red_hue {}, saturation {})",
                        c.warmth, c.red_hue, c.saturation
                    ));
                }
                Some(Answer {
                    step: STEPS[s - 1].0.into(),
                    question: q,
                    answer,
                    ok: pick == 0,
                })
            })
            .collect();
        let usb = match d.info.usb_id {
            Some((v, p)) => format!("{v:04x}:{p:04x}"),
            None if d.info.is_virtual => t("ta.virtual"),
            None => "–".into(),
        };
        Some(DeviceReport {
            app_version: env!("CARGO_PKG_VERSION").into(),
            os: format!("Windows ({})", std::env::consts::ARCH),
            date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            model_id: m.id.clone(),
            vendor: m.vendor.clone(),
            model_name: m.name.clone(),
            family: family_name(m.family).into(),
            catalog_status: m.status.label_de().into(),
            usb_id: usb,
            firmware: d.firmware.clone().unwrap_or_default(),
            framebuffer: format!("{}×{}", m.framebuffer.width, m.framebuffer.height),
            rotation: self.display_rotation(&a.key).degrees(),
            answers,
            note: a.note.clone(),
        })
    }

    fn assist_save(&mut self) -> Option<PathBuf> {
        let r = self.assist_report()?;
        let dir = reports_dir()?;
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.show_toast(tf("ta.save_failed", &[("e", &e.to_string())]));
            return None;
        }
        let stem = format!(
            "geraetetest-{}-{}",
            crate::editor::file_stem_for(&r.model_id),
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let md = dir.join(format!("{stem}.md"));
        let res = std::fs::write(&md, r.to_markdown())
            .and_then(|_| std::fs::write(dir.join(format!("{stem}.json")), r.to_json()));
        match res {
            Ok(()) => {
                if let Some(a) = &mut self.assist {
                    a.saved = Some(md.clone());
                }
                self.push_assist();
                Some(md)
            }
            Err(e) => {
                self.show_toast(tf("ta.save_failed", &[("e", &e.to_string())]));
                None
            }
        }
    }

    fn assist_issue(&mut self) {
        let Some(repo) = ISSUE_REPO else { return };
        // Erst speichern: Die Adresse kann den Bericht kürzen, die Datei nicht.
        if self.assist.as_ref().is_some_and(|a| a.saved.is_none()) {
            self.assist_save();
        }
        if let Some(r) = self.assist_report() {
            open_external(&r.issue_url(repo));
        }
    }

    pub(super) fn push_assist(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Ta>();
        let Some(a) = &self.assist else {
            g.set_open(false);
            return;
        };
        let name = self
            .device(&a.key)
            .and_then(|d| info_label(&d.info))
            .unwrap_or_else(|| a.key.clone());
        g.set_open(true);
        g.set_device(name.into());
        g.set_step(a.step as i32);
        g.set_total(a.total as i32);
        g.set_can_issue(ISSUE_REPO.is_some());
        g.set_sends_light(a.total >= 4);
        g.set_step_name(
            a.step
                .checked_sub(1)
                .and_then(|i| STEPS.get(i))
                .map_or("", |s| s.0)
                .into(),
        );
        if a.step >= 1 && a.step <= a.total {
            let (q, hint, opts) = Self::question(a.step);
            g.set_question(q.into());
            g.set_hint(hint.into());
            g.set_options(ModelRc::from(Rc::new(VecModel::from(opts))));
            g.set_picked(a.picks[a.step - 1].map_or(-1, |p| p as i32));
        }
        let show = a.step >= 1 && a.step <= a.total;
        match a.preview.as_ref().filter(|_| show) {
            Some(img) => {
                g.set_preview(crate::editor::to_image(img));
                g.set_has_preview(true);
            }
            None => g.set_has_preview(false),
        }
        let ok = a.picks.iter().filter(|p| **p == Some(0)).count();
        g.set_ok_count(ok as i32);
        g.set_summary(
            t(if ok == a.total {
                "ta.sum_ok"
            } else {
                "ta.sum_bad"
            })
            .into(),
        );
        g.set_saved(
            a.saved
                .as_ref()
                .map(|p| tf("ta.saved", &[("path", &p.display().to_string())]))
                .unwrap_or_default()
                .into(),
        );
    }

    // ------------------------------------------------------------------ Hilfe und Rundgang

    pub(super) fn push_help(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Hp>();
        let topics: Vec<SharedString> = TOPICS
            .iter()
            .map(|n| SharedString::from(t(&format!("help.{n}.title"))))
            .collect();
        g.set_topics(ModelRc::from(Rc::new(VecModel::from(topics))));
        let i = (g.get_topic().max(0) as usize).min(TOPICS.len() - 1);
        g.set_topic_title(t(&format!("help.{}.title", TOPICS[i])).into());
        g.set_topic_text(t(&format!("help.{}.text", TOPICS[i])).into());
        g.set_tour_total(TOUR.len() as i32);
        match self.tour_step {
            Some(s) => {
                // Der Rundgang zeigt auf die rechte Spalte: aufklappen (nur für jetzt).
                w.global::<crate::Vw>().set_right_collapsed(false);
                g.set_tour_open(true);
                g.set_tour_step(s as i32);
                g.set_tour_title(t(&format!("tour.{}.title", TOUR[s])).into());
                g.set_tour_text(t(&format!("tour.{}.text", TOUR[s])).into());
                g.set_tour_key(TOUR[s].into());
                g.set_tour_spot(TOUR[s] != "welcome");
            }
            None => g.set_tour_open(false),
        }
    }

    /// Bibliothek zeigen, Dialoge schließen (der Rundgang zeigt auf deren Elemente).
    fn tour_prepare(&mut self) {
        if let Some(w) = &self.window {
            w.set_tab(0);
            w.set_settings_open(false);
            w.global::<Hp>().set_help_open(false);
        }
    }

    /// Rundgang beim ersten Start.
    pub(super) fn maybe_start_tour(&mut self) {
        if !self.settings.tour_done {
            self.tour_prepare();
            self.tour_step = Some(0);
            self.push_help();
        }
    }

    fn tour_go(&mut self, delta: i32) {
        let Some(s) = self.tour_step else { return };
        let n = s as i32 + delta;
        if n < 0 {
            return;
        }
        if n as usize >= TOUR.len() {
            self.tour_end();
            return;
        }
        self.tour_step = Some(n as usize);
        // Der Rundgang zeigt alles auf der Bibliothek (dort liegen die Elemente).
        self.tour_prepare();
        self.push_help();
    }

    fn tour_end(&mut self) {
        self.tour_step = None;
        if !self.settings.tour_done {
            self.settings.tour_done = true;
            self.schedule_save();
        }
        self.push_help();
    }
}

pub fn wire(w: &AppWindow) {
    let ta = w.global::<Ta>();
    ta.on_start(|key| {
        with_app(|a| a.assist_start(key.as_str()));
    });
    ta.on_choose(|i| {
        with_app(|a| a.assist_choose(i.max(0) as usize));
    });
    ta.on_next(|| {
        with_app(|a| a.assist_next());
    });
    ta.on_back(|| {
        with_app(|a| a.assist_back());
    });
    ta.on_close(|| {
        with_app(|a| a.assist_close());
    });
    ta.on_tone_changed(|| {
        with_app(|a| a.assist_tone());
    });
    ta.on_light(|high| {
        with_app(|a| a.assist_light(high));
    });
    ta.on_note(|text| {
        with_app(|a| {
            if let Some(s) = &mut a.assist {
                s.note = text.to_string();
            }
        });
    });
    ta.on_save(|| {
        with_app(|a| {
            a.assist_save();
        });
    });
    ta.on_open_folder(|| {
        with_app(|a| {
            if let Some(p) = a.assist.as_ref().and_then(|s| s.saved.clone())
                && let Some(dir) = p.parent()
            {
                open_external(&dir.display().to_string());
            }
        });
    });
    ta.on_issue(|| {
        with_app(|a| a.assist_issue());
    });

    let hp = w.global::<Hp>();
    hp.on_show_topic(|i| {
        with_app(|a| {
            if let Some(w) = &a.window {
                w.global::<Hp>().set_topic(i);
            }
            a.push_help();
        });
    });
    hp.on_tour_next(|| {
        with_app(|a| a.tour_go(1));
    });
    hp.on_tour_back(|| {
        with_app(|a| a.tour_go(-1));
    });
    hp.on_tour_end(|| {
        with_app(|a| a.tour_end());
    });
    hp.on_tour_start(|| {
        with_app(|a| {
            a.tour_prepare();
            a.tour_step = Some(0);
            if let Some(w) = &a.window {
                w.set_tab(0);
            }
            a.push_help();
        });
    });
}
