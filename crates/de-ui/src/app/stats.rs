// SPDX-License-Identifier: GPL-3.0-or-later
//! Anonyme Zahlen für „Entdecken“: wie oft ein Theme heruntergeladen und als Favorit markiert
//! wurde. Gesendet wird nur die Theme-Kennung, das Ereignis und eine zufällige Kennung dieser
//! Installation (damit niemand doppelt zählt). Kein GitHub-Konto, kein Name. Abschaltbar in den
//! Einstellungen; welche Themes man favorisiert hat, bleibt trotzdem nur in der Bibliothek.

use super::*;
use crate::St;
use de_ui::store;
use std::path::Path;

/// Zufällige Kennung (32 Hexzeichen) aus dem Zufallsgenerator von Windows.
#[cfg(windows)]
fn random_id() -> Option<String> {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    let mut b = [0u8; 16];
    // SAFETY: gültiger Puffer; ohne Algorithmus-Handle mit SYSTEM_PREFERRED_RNG erlaubt.
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .ok()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(not(windows))]
fn random_id() -> Option<String> {
    None
}

/// Theme-Kennung aus dem Pfad einer heruntergeladenen Datei (`<Themes>/<id>.detheme`).
pub(super) fn theme_id_of(themes: &Path, path: &Path) -> Option<String> {
    if path.parent()? != themes || path.extension()? != "detheme" {
        return None;
    }
    let id = path.file_stem()?.to_str()?;
    store::valid_id(id).then(|| id.to_string())
}

/// JSON für `POST /api/stats`.
fn body(theme: &str, event: &str, client: &str) -> String {
    serde_json::json!({ "theme": theme, "event": event, "client": client }).to_string()
}

impl App {
    /// Kennung dieser Installation (beim ersten Mal erzeugt und gespeichert).
    fn stats_client(&mut self) -> Option<String> {
        if self.settings.stats_id.len() != 32 {
            self.settings.stats_id = random_id()?;
            self.schedule_save();
        }
        Some(self.settings.stats_id.clone())
    }

    /// Ereignis senden, im Hintergrund; Fehler bleiben still (es ist nur eine Zahl).
    pub(super) fn stats_send(&mut self, theme: &str, event: &'static str) {
        if !self.settings.send_stats || !store::valid_id(theme) {
            return;
        }
        let Some(client) = self.stats_client() else {
            return;
        };
        let b = body(theme, event, &client);
        std::thread::spawn(move || {
            let _ = store::request(
                "POST",
                &format!("{}/api/stats", store::share_url()),
                &[("Content-Type", "application/json")],
                Some(b.as_bytes()),
                16 * 1024,
            );
        });
    }

    /// Favorit in der Bibliothek geändert: zählt nur bei Themes aus „Entdecken“.
    pub(super) fn stats_fav(&mut self, path: &Path, on: bool) {
        let Some(themes) = self.dir.as_ref().map(|d| super::discover::themes_dir(d)) else {
            return;
        };
        if let Some(id) = theme_id_of(&themes, path) {
            self.stats_send(&id, if on { "fav" } else { "unfav" });
        }
    }

    fn send_stats_changed(&mut self, on: bool) {
        self.settings.send_stats = on;
        self.schedule_save();
    }
}

pub(super) fn wire(w: &AppWindow) {
    w.global::<St>().on_send_stats_changed(|v| {
        with_app(|a| a.send_stats_changed(v));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_downloaded_themes_count() {
        let t = Path::new("C:/x/Themes");
        assert_eq!(
            theme_id_of(t, &t.join("neon-clock.detheme")).as_deref(),
            Some("neon-clock")
        );
        assert_eq!(theme_id_of(t, &t.join("bild.png")), None);
        assert_eq!(theme_id_of(t, Path::new("C:/y/neon-clock.detheme")), None);
        assert_eq!(theme_id_of(t, &t.join("../x.detheme")), None);
    }

    #[test]
    fn body_has_no_personal_data() {
        let v: serde_json::Value = serde_json::from_str(&body("a", "download", "ab")).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 3);
    }

    #[cfg(windows)]
    #[test]
    fn random_ids_differ() {
        let (a, b) = (random_id().unwrap(), random_id().unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}
