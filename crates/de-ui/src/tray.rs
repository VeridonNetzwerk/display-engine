// SPDX-License-Identifier: GPL-3.0-or-later
//! Symbol im Infobereich mit Menü: Status, Öffnen, Helligkeit, Profile, Beenden.

use crate::app::post;
use de_ui::i18n::t;
use std::sync::{Arc, Mutex};
use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const LEVELS: [u8; 5] = [10, 25, 50, 75, 100];

pub struct Tray {
    _icon: TrayIcon,
    status: MenuItem,
    open: MenuItem,
    brightness: Submenu,
    levels: Vec<CheckMenuItem>,
    profiles: Submenu,
    /// Menüpunkte der Profile, in der Reihenfolge der Liste.
    profile_items: Mutex<Vec<MenuItem>>,
    profile_ids: Arc<Mutex<Vec<MenuId>>>,
    quit: MenuItem,
}

fn icon() -> Option<Icon> {
    let img = image::load_from_memory(include_bytes!("../ui/icon.png")).ok()?;
    let img = image::imageops::resize(
        &img.to_rgba8(),
        32,
        32,
        image::imageops::FilterType::Triangle,
    );
    Icon::from_rgba(img.into_raw(), 32, 32).ok()
}

impl Tray {
    pub fn create(brightness: u8) -> Result<Tray, String> {
        let status = MenuItem::new("Display Engine", false, None);
        let open = MenuItem::new(t("tray.open"), true, None);
        let bright = Submenu::new(t("tray.brightness"), true);
        let levels: Vec<CheckMenuItem> = LEVELS
            .iter()
            .map(|l| CheckMenuItem::new(format!("{l} %"), true, *l == brightness, None))
            .collect();
        for l in &levels {
            bright.append(l).map_err(|e| e.to_string())?;
        }
        let profiles = Submenu::new(t("tray.profiles"), false);
        let profile_ids: Arc<Mutex<Vec<MenuId>>> = Arc::default();
        let quit = MenuItem::new(t("tray.quit"), true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &status,
            &PredefinedMenuItem::separator(),
            &open,
            &bright,
            &profiles,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .map_err(|e| e.to_string())?;

        let mut b = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Display Engine");
        if let Some(i) = icon() {
            b = b.with_icon(i);
        }
        let icon = b.build().map_err(|e| e.to_string())?;

        TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                post(|a| a.open_window());
            }
        }));
        let ids = (
            open.id().clone(),
            quit.id().clone(),
            levels.iter().map(|l| l.id().clone()).collect::<Vec<_>>(),
            profile_ids.clone(),
        );
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if e.id == ids.0 {
                post(|a| a.open_window());
            } else if e.id == ids.1 {
                let _ = slint::invoke_from_event_loop(|| {
                    // Ungespeichertes Theme im Editor: erst fragen.
                    if crate::editor::confirm_discard() {
                        let _ = slint::quit_event_loop();
                    }
                });
            } else if let Some(i) = ids.2.iter().position(|id| *id == e.id) {
                let level = LEVELS[i];
                post(move |a| a.set_brightness_from_tray(level));
            } else if let Some(i) = ids
                .3
                .lock()
                .ok()
                .and_then(|v| v.iter().position(|id| *id == e.id))
            {
                post(move |a| {
                    let r = a.apply_profile(i);
                    a.show_toast(r.unwrap_or_else(|e| e));
                });
            }
        })));

        Ok(Tray {
            _icon: icon,
            status,
            open,
            brightness: bright,
            levels,
            profiles,
            profile_items: Mutex::default(),
            profile_ids,
            quit,
        })
    }

    /// Profile neu ins Menü schreiben.
    pub fn set_profiles(&self, names: &[String]) {
        let Ok(mut items) = self.profile_items.lock() else {
            return;
        };
        for it in items.drain(..) {
            let _ = self.profiles.remove(&it);
        }
        let mut ids = Vec::new();
        for n in names {
            let it = MenuItem::new(n, true, None);
            if self.profiles.append(&it).is_ok() {
                ids.push(it.id().clone());
                items.push(it);
            }
        }
        self.profiles.set_enabled(!items.is_empty());
        if let Ok(mut v) = self.profile_ids.lock() {
            *v = ids;
        }
    }

    pub fn set_status(&self, text: &str) {
        self.status.set_text(text);
    }

    pub fn set_brightness_checked(&self, b: u8) {
        for (l, item) in LEVELS.iter().zip(&self.levels) {
            item.set_checked(*l == b);
        }
    }

    pub fn retranslate(&self) {
        self.open.set_text(t("tray.open"));
        self.brightness.set_text(t("tray.brightness"));
        self.profiles.set_text(t("tray.profiles"));
        self.quit.set_text(t("tray.quit"));
    }
}
