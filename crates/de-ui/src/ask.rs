// SPDX-License-Identifier: GPL-3.0-or-later
//! Questions and messages as their own area in the window. Nothing blocks: what should happen after
//! the answer comes along as a function.

use std::cell::RefCell;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::i18n::t;
use crate::{AppWindow, Ask};

type Then = Box<dyn FnOnce(usize)>;

thread_local! {
    static PENDING: RefCell<Option<Then>> = const { RefCell::new(None) };
}

/// Shows the question. The first button is the most important; `then` gets its number, nothing
/// happens on Esc or a click next to it.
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

/// Message with one button.
pub fn notify(w: &AppWindow, title: &str, text: &str) {
    ask(w, title, text, &[t("tut.ok")], false, |_| {});
}

pub fn wire(w: &AppWindow) {
    let weak = w.as_weak();
    w.global::<Ask>().on_answer(move |i| {
        if let Some(w) = weak.upgrade() {
            w.global::<Ask>().set_open(false);
        }
        // Remove it first, then call: the function may itself ask again.
        let then = PENDING.with(|p| p.borrow_mut().take());
        if let (Some(then), Ok(i)) = (then, usize::try_from(i)) {
            then(i);
        }
    });
}
