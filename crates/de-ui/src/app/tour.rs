// SPDX-License-Identifier: GPL-3.0-or-later
//! Tutorial: Auswahl (kurz, ausführlich, später, überspringen), Schritte mit Markierung
//! und ein eigenes Tutorial für den Theme-Editor.

use slint::ComponentHandle;

use super::App;
use super::with_app;
use crate::editor::Probe;
use crate::i18n::t;
use crate::{AppWindow, Ed, Hp, St, Vw};

const SHORT: &[&str] = &[
    "welcome",
    "picker",
    "tabs",
    "add",
    "tiles",
    "props",
    "show",
    "discover",
    "tray",
    "editor_tab",
    "again",
];

const LONG: &[&str] = &[
    "welcome",
    "picker",
    "tabs",
    "add",
    "sources",
    "tiles",
    "multi",
    "search",
    "view",
    "props",
    "adjust",
    "show",
    "pin",
    "collapse",
    "discover",
    "discover_find",
    "discover_detail",
    "discover_share",
    "converter",
    "devices",
    "set_general",
    "set_perf",
    "set_audio",
    "set_advanced",
    "set_sensors",
    "tray",
    "editor_tab",
    "again",
];

const EDITOR_SHORT: &[&str] = &[
    "e_welcome",
    "e_file",
    "e_insert",
    "e_canvas",
    "e_controls",
    "e_explorer",
    "e_props",
    "e_timeline",
    "e_show",
    "again",
];

const EDITOR_LONG: &[&str] = &[
    "e_welcome",
    "e_file",
    "e_insert",
    "e_live",
    "e_blocks",
    "e_music",
    "e_canvas",
    "e_controls",
    // Zum Mitmachen: weiter geht es, sobald es getan ist
    "e_add_task",
    "e_move_task",
    "e_size_task",
    "e_nudge_task",
    "e_delete_task",
    "e_undo_task",
    "e_handles",
    "e_arrange",
    "e_explorer",
    "e_props",
    "e_user",
    "e_fx",
    "e_timeline",
    "e_record",
    "e_keys",
    "e_3d",
    "e_3dprops",
    "e_keysboard",
    "e_show",
    "again",
];

/// Schritte, die auf ein Element zeigen. Alle anderen liegen als Karte unten rechts,
/// damit die erklärte Seite sichtbar bleibt.
const SPOTS: &[&str] = &[
    "picker",
    "tabs",
    "add",
    "sources",
    "tiles",
    "multi",
    "search",
    "view",
    "props",
    "adjust",
    "show",
    "collapse",
    "discover",
    "converter",
    "devices",
    "editor_tab",
    "again",
    "e_file",
    "e_insert",
    "e_live",
    "e_blocks",
    "e_music",
    "e_canvas",
    "e_handles",
    "e_arrange",
    "e_explorer",
    "e_props",
    "e_user",
    "e_fx",
    "e_timeline",
    "e_record",
    "e_keys",
    "e_3d",
    "e_3dprops",
    "e_show",
];

/// Schritte, in denen man selbst etwas tut: nichts ist abgedunkelt oder gesperrt.
fn is_task(key: &str) -> bool {
    key.ends_with("_task")
}

/// Ist die Aufgabe erledigt? `base` ist der Stand beim Öffnen des Schritts.
fn task_done(key: &str, base: &Probe, now: &Probe) -> bool {
    // Verschoben oder vergrößert zählt nur, wenn dieselbe Ebene gewählt blieb.
    let same = base.sel.is_some() && base.sel == now.sel && base.layers == now.layers;
    match key {
        "e_add_task" | "e_undo_task" => now.layers > base.layers,
        "e_delete_task" => now.layers < base.layers,
        "e_move_task" | "e_nudge_task" => {
            same && (base.rect.0, base.rect.1) != (now.rect.0, now.rect.1)
        }
        "e_size_task" => same && (base.rect.2, base.rect.3) != (now.rect.2, now.rect.3),
        _ => false,
    }
}

/// Schritte ohne Ziel, die in der Mitte stehen.
const CENTERED: &[&str] = &["welcome", "tray", "e_welcome"];

const EDITOR_TAB: i32 = 4;

#[derive(Default)]
pub struct Tour {
    /// Stand des Editors beim Öffnen einer Aufgabe.
    base: Option<Probe>,
    /// Offene Auswahlkarte: 1 Programm, 2 Editor.
    choice: i32,
    steps: &'static [&'static str],
    step: usize,
    /// Editor-Auswahl mit „Später“ geschlossen: bis zum nächsten Start Ruhe.
    editor_later: bool,
}

/// Reiter, auf dem ein Schritt spielt. `None`: so lassen.
fn tab_of(key: &str) -> Option<i32> {
    Some(match key {
        "again" => return None,
        "discover" | "discover_find" | "discover_detail" | "discover_share" => 1,
        "converter" => 2,
        "devices" => 3,
        k if k.starts_with("e_") => EDITOR_TAB,
        _ => 0,
    })
}

/// Seite der Einstellungen, die ein Schritt zeigt.
fn settings_page(key: &str) -> Option<i32> {
    Some(match key {
        "set_general" => 0,
        "set_perf" => 1,
        "set_audio" => 2,
        "set_advanced" => 3,
        "set_sensors" => 5,
        _ => return None,
    })
}

impl App {
    pub(super) fn push_tour(&mut self) {
        let Some(w) = self.window.clone_strong_opt() else {
            return;
        };
        let g = w.global::<Hp>();
        g.set_tour_choice(self.tour.choice);
        let key = self.tour.steps.get(self.tour.step).copied();
        g.set_tour_open(self.tour.choice != 0 || key.is_some());
        let Some(key) = key else {
            g.set_tour_key("".into());
            return;
        };
        g.set_tour_total(self.tour.steps.len() as i32);
        g.set_tour_step(self.tour.step as i32);
        g.set_tour_title(t(&format!("tut.{key}.title")).into());
        g.set_tour_text(t(&format!("tut.{key}.text")).into());
        if g.get_tour_key() != key {
            g.set_spot_w(0.0);
        }
        g.set_tour_key(key.into());
        g.set_tour_spot(SPOTS.contains(&key));
        g.set_tour_corner(!SPOTS.contains(&key) && !CENTERED.contains(&key));
        g.set_tour_task(is_task(key));
    }

    /// Seite, Dialoge und Editor so herrichten, wie der Schritt sie braucht.
    fn tour_prepare(&mut self) {
        let Some(key) = self.tour.steps.get(self.tour.step).copied() else {
            return;
        };
        let Some(w) = self.window.clone_strong_opt() else {
            return;
        };
        w.global::<Hp>().set_help_open(false);
        if let Some(tab) = tab_of(key) {
            w.set_tab(tab);
        }
        match settings_page(key) {
            Some(page) => {
                w.global::<St>().set_page(page);
                w.set_settings_open(true);
            }
            None => w.set_settings_open(false),
        }
        // Manche Schritte zeigen auf die rechte Spalte (nur für jetzt aufklappen).
        w.global::<Vw>().set_right_collapsed(false);
        if key.starts_with("e_") {
            if !self.editor.has_theme() {
                self.editor.template(Some(&w));
            }
            let timeline = matches!(key, "e_timeline" | "e_record" | "e_keys" | "e_3dprops");
            // Diese Schritte erklären Dinge, die es in der einfachen Ansicht nicht gibt.
            if timeline || matches!(key, "e_fx" | "e_user") {
                w.global::<Ed>().set_advanced(true);
            }
            if w.global::<Ed>().get_tl_open() != timeline {
                self.editor.tl_toggle(&w);
            }
        }
        self.tour.base = is_task(key).then(|| self.editor.probe());
    }

    /// Läuft im Takt des Editors: eine erledigte Aufgabe blättert von selbst weiter.
    pub(super) fn tour_check(&mut self) {
        let (Some(key), Some(base)) = (self.tour.steps.get(self.tour.step), self.tour.base) else {
            return;
        };
        let now = self.editor.probe();
        if now.busy {
            return;
        }
        if task_done(key, &base, &now) {
            self.tour_go(1);
        } else if base.sel != now.sel {
            // Andere Ebene gewählt: ab jetzt zählt die.
            self.tour.base = Some(now);
        }
    }

    fn tour_show(&mut self) {
        self.tour_prepare();
        self.push_tour();
    }

    /// Beim ersten Start: erst die Einrichtung, dann die Auswahl des Tutorials.
    pub(super) fn maybe_start_tour(&mut self) {
        if !self.settings.setup_done {
            if let Some(w) = self.window.clone_strong_opt() {
                w.set_setup_step(0);
                w.set_setup_open(true);
            }
        } else if !self.settings.tutorial_done {
            self.tour.choice = 1;
            self.push_tour();
        }
    }

    pub(super) fn setup_finished(&mut self) {
        if !self.settings.setup_done {
            self.settings.setup_done = true;
            self.schedule_save();
        }
        self.maybe_start_tour();
    }

    fn setup_restart(&mut self) {
        let Some(w) = self.window.clone_strong_opt() else {
            return;
        };
        self.tour.steps = &[];
        self.tour.choice = 0;
        self.push_tour();
        w.set_settings_open(false);
        w.set_setup_step(0);
        w.set_setup_open(true);
    }

    /// Beim ersten Öffnen des Editors dessen Tutorial anbieten.
    fn tour_tab_changed(&mut self, tab: i32) {
        let idle = self.tour.choice == 0 && self.tour.steps.is_empty();
        if tab == EDITOR_TAB
            && idle
            && !self.tour.editor_later
            && !self.settings.editor_tutorial_done
        {
            self.tour.choice = 2;
            self.push_tour();
        }
    }

    fn tour_done(&mut self, editor: bool) {
        let done = if editor {
            &mut self.settings.editor_tutorial_done
        } else {
            &mut self.settings.tutorial_done
        };
        if !*done {
            *done = true;
            self.schedule_save();
        }
    }

    /// 1 kurz, 2 ausführlich, 3 später, 4 überspringen.
    fn tour_choose(&mut self, what: i32) {
        let editor = self.tour.choice == 2;
        if self.tour.choice == 0 {
            return;
        }
        self.tour.choice = 0;
        self.tour.step = 0;
        self.tour.steps = match (what, editor) {
            (1, false) => SHORT,
            (2, false) => LONG,
            (1, true) => EDITOR_SHORT,
            (2, true) => EDITOR_LONG,
            (4, _) => &["again"],
            _ => &[],
        };
        if what == 3 {
            self.tour.editor_later |= editor;
        } else {
            self.tour_done(editor);
        }
        self.tour_show();
    }

    fn tour_go(&mut self, delta: i32) {
        if self.tour.steps.is_empty() {
            return;
        }
        let n = self.tour.step as i32 + delta;
        if n < 0 {
            return;
        }
        if n as usize >= self.tour.steps.len() {
            self.tour_close();
            return;
        }
        self.tour.step = n as usize;
        self.tour_show();
    }

    /// Abbrechen: erst noch zeigen, wo man neu startet, dann schließen.
    fn tour_end(&mut self) {
        if self.tour.choice != 0 {
            self.tour_choose(3);
        } else if self.tour.steps.get(self.tour.step) == Some(&"again") {
            self.tour_close();
        } else if !self.tour.steps.is_empty() {
            self.tour.step = self.tour.steps.len() - 1;
            self.tour_show();
        }
    }

    fn tour_close(&mut self) {
        let last = self.tour.steps;
        self.tour.steps = &[];
        self.tour.step = 0;
        self.tour.base = None;
        if let Some(w) = self.window.clone_strong_opt() {
            w.set_settings_open(false);
            // Nach dem Programm-Tutorial zurück zur Bibliothek; im Editor bleibt man dort.
            if last.len() > 1 && !last[0].starts_with("e_") {
                w.set_tab(0);
            }
            if w.global::<Ed>().get_tl_open() {
                self.editor.tl_toggle(&w);
            }
        }
        self.push_tour();
    }

    /// „Rundgang“ in der Hilfe: im Editor dessen Auswahl, sonst die des Programms.
    fn tour_restart(&mut self) {
        let Some(w) = self.window.clone_strong_opt() else {
            return;
        };
        w.global::<Hp>().set_help_open(false);
        self.tour.steps = &[];
        self.tour.choice = if w.get_tab() == EDITOR_TAB { 2 } else { 1 };
        self.push_tour();
    }
}

trait CloneStrongOpt {
    fn clone_strong_opt(&self) -> Option<AppWindow>;
}

impl CloneStrongOpt for Option<AppWindow> {
    fn clone_strong_opt(&self) -> Option<AppWindow> {
        self.as_ref().map(ComponentHandle::clone_strong)
    }
}

pub fn wire(w: &AppWindow) {
    w.on_setup_finished(|| {
        with_app(|a| a.setup_finished());
    });
    let hp = w.global::<Hp>();
    hp.on_setup_start(|| {
        with_app(|a| a.setup_restart());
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
        with_app(|a| a.tour_restart());
    });
    hp.on_tour_choose(|what| {
        with_app(|a| a.tour_choose(what));
    });
    hp.on_tab_changed(|tab| {
        with_app(|a| a.tour_tab_changed(tab));
    });
}
