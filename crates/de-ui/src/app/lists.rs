// SPDX-License-Identifier: GPL-3.0-or-later
//! Eigene Sammlungen in „Entdecken“ und die Autorenseite. Sammlungen liegen nur in den
//! Einstellungen dieses Rechners; der Server erfährt davon nichts.

use super::*;
use crate::Dc;
use de_core::settings::{Settings, ThemeList};
use de_ui::store;

/// Längster Name einer Sammlung (Zeichen).
const NAME_MAX: usize = 40;
/// Höchstens so viele Sammlungen.
const LISTS_MAX: usize = 50;

/// Filter-Schlüssel „c<Nummer>“ → Nummer.
pub(super) fn list_index(key: &str) -> Option<usize> {
    key.strip_prefix('c')?.parse().ok()
}

/// Theme in Sammlung `i` an- oder abwählen.
fn toggle_in_list(s: &mut Settings, i: usize, id: &str) {
    let Some(l) = s.collections.get_mut(i) else {
        return;
    };
    match l.ids.iter().position(|x| x == id) {
        Some(p) => {
            l.ids.remove(p);
        }
        None => l.ids.push(id.to_string()),
    }
}

/// Sammlung anlegen (gleicher Name, ohne Groß/klein: die vorhandene) und `id` hinzufügen,
/// falls nicht leer. Gibt die Nummer der Sammlung zurück.
fn new_list(s: &mut Settings, name: &str, id: &str) -> Option<usize> {
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect();
    if name.is_empty() {
        return None;
    }
    let i = match s
        .collections
        .iter()
        .position(|l| l.name.to_lowercase() == name.to_lowercase())
    {
        Some(i) => i,
        None => {
            if s.collections.len() >= LISTS_MAX {
                return None;
            }
            s.collections.push(ThemeList {
                name,
                ids: Vec::new(),
            });
            s.collections.len() - 1
        }
    };
    if !id.is_empty() && !s.collections[i].ids.iter().any(|x| x == id) {
        s.collections[i].ids.push(id.to_string());
    }
    Some(i)
}

/// Filter-Schlüssel nach dem Löschen von Sammlung `gone` (spätere rücken nach).
fn key_after_delete(key: &str, gone: usize) -> String {
    match list_index(key) {
        Some(i) if i == gone => String::new(),
        Some(i) if i > gone => format!("c{}", i - 1),
        _ => key.to_string(),
    }
}

impl App {
    fn dc_list_toggle(&mut self, id: String, i: i32) {
        if !store::valid_id(&id) || i < 0 {
            return;
        }
        toggle_in_list(&mut self.settings, i as usize, &id);
        self.schedule_save();
        self.push_discover();
    }

    fn dc_list_new(&mut self, name: String, id: String) {
        let id = if store::valid_id(&id) {
            id
        } else {
            String::new()
        };
        match new_list(&mut self.settings, &name, &id) {
            Some(i) => {
                let n = self.settings.collections[i].name.clone();
                self.show_toast(tf("dc.list.saved", &[("0", &n)]));
                self.schedule_save();
                self.push_discover();
            }
            None => self.show_toast(t("dc.list.invalid")),
        }
    }

    fn dc_list_delete(&mut self, i: i32) {
        if i < 0 || i as usize >= self.settings.collections.len() {
            return;
        }
        let gone = self.settings.collections.remove(i as usize);
        if let Some(w) = &self.window {
            let g = w.global::<Dc>();
            g.set_list(key_after_delete(&g.get_list(), i as usize).into());
        }
        self.show_toast(tf("dc.list.deleted", &[("0", &gone.name)]));
        self.schedule_save();
        self.push_discover();
    }

    fn dc_open_author(&mut self, login: String) {
        // GitHub-Namen: Buchstaben, Ziffern, Bindestrich, höchstens 39 Zeichen.
        let ok = !login.is_empty()
            && login.len() <= 39
            && login.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if ok {
            help::open_external(&format!("https://github.com/{login}"));
        }
    }
}

pub(super) fn wire(w: &AppWindow) {
    let g = w.global::<Dc>();
    g.on_list_toggle(|id, i| {
        with_app(|a| a.dc_list_toggle(id.to_string(), i));
    });
    g.on_list_new(|name, id| {
        with_app(|a| a.dc_list_new(name.to_string(), id.to_string()));
    });
    g.on_list_delete(|i| {
        with_app(|a| a.dc_list_delete(i));
    });
    g.on_open_author(|login| {
        with_app(|a| a.dc_open_author(login.to_string()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_reuse_names_and_toggle() {
        let mut s = Settings::default();
        assert_eq!(new_list(&mut s, "  Anime ", "a"), Some(0));
        assert_eq!(
            new_list(&mut s, "anime", "b"),
            Some(0),
            "gleicher Name: dieselbe Sammlung"
        );
        assert_eq!(new_list(&mut s, "anime", "b"), Some(0));
        assert_eq!(s.collections[0].ids, ["a", "b"]);
        assert_eq!(new_list(&mut s, "   ", "a"), None);
        assert_eq!(
            new_list(&mut s, &"x".repeat(80), "").map(|i| s.collections[i].name.len()),
            Some(40)
        );
        toggle_in_list(&mut s, 0, "a");
        assert_eq!(s.collections[0].ids, ["b"]);
        toggle_in_list(&mut s, 9, "a");
    }

    #[test]
    fn filter_follows_deleted_list() {
        assert_eq!(key_after_delete("c2", 2), "");
        assert_eq!(key_after_delete("c3", 1), "c2");
        assert_eq!(key_after_delete("c0", 1), "c0");
        assert_eq!(key_after_delete("fav", 0), "fav");
    }
}
