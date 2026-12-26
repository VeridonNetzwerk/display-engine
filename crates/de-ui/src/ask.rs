// SPDX-License-Identifier: GPL-3.0-or-later
//! Rückfragen und Meldungen als eigene Fläche im Fenster. Nichts blockiert: was nach der
//! Antwort passieren soll, kommt als Funktion mit.

use std::cell::RefCell;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::i18n::t;
use crate::{AppWindow, Ask};

type Then = Box<dyn FnOnce(usize)>;

thread_local! {
    static PENDING: RefCell<Option<Then>> = const { RefCell::new(None) };
}

/// Zeigt die Frage. Der erste Knopf ist der wichtigste; `then` bekommt seine Nummer,
/// bei Esc oder Klick daneben passiert nichts.
pub fn ask(
    w: &AppWindow,
    title: &str,
    text: &str,
    buttons: &[String],
    danger: bool,
    then: impl FnOnce(usize) + 'static,
) {
    PENDING.with(|p| *p.borrow_mut() = Some(Box::new(then)));
    let g = w.global::<Ask>();
    g.set_title(title.into());
    g.set_text(text.into());
    let names: Vec<SharedString> = buttons.iter().map(Into::into).collect();
    g.set_buttons(ModelRc::new(VecModel::from(names)));
    g.set_danger(danger);
    g.set_open(true);
}

/// Meldung mit einem Knopf.
pub fn notify(w: &AppWindow, title: &str, text: &str) {
    ask(w, title, text, &[t("tut.ok")], false, |_| {});
}

pub fn wire(w: &AppWindow) {
    let weak = w.as_weak();
    w.global::<Ask>().on_answer(move |i| {
        if let Some(w) = weak.upgrade() {
            w.global::<Ask>().set_open(false);
        }
        // Erst herausnehmen, dann rufen: die Funktion darf selbst wieder fragen.
        let then = PENDING.with(|p| p.borrow_mut().take());
        if let (Some(then), Ok(i)) = (then, usize::try_from(i)) {
            then(i);
        }
    });
}
