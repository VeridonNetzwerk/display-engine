// SPDX-License-Identifier: GPL-3.0-or-later
//! Farbausgleich je Display mit Standard je Modell. Die Korrektur passiert in der Software,
//! bevor ein Bild gesendet wird; die Displays melden keine eigenen Farbwerte.

use super::*;
use crate::Cc;
use de_core::settings::ColorCorrection;

/// Laufende Kalibrierung: Display und Zustand von vorher (zum Abbrechen).
pub struct Calib {
    key: String,
    prev_color: Option<ColorCorrection>,
    prev_playlist: Option<u64>,
    prev_item: Option<u64>,
    step: i32,
}

/// Prozentwerte in den Faktor für die Bildkorrektur umrechnen.
pub fn fix_of(c: ColorCorrection) -> de_render::ColorFix {
    let t = warmth_gain(c.warmth);
    de_render::ColorFix {
        gain: [
            c.red as f32 / 100.0 * t[0],
            c.green as f32 / 100.0 * t[1],
            c.blue as f32 / 100.0 * t[2],
        ],
        saturation: c.saturation as f32 / 100.0,
        gamma: c.gamma as f32 / 100.0,
        channel_gamma: [
            c.red_gamma as f32 / 100.0,
            c.green_gamma as f32 / 100.0,
            c.blue_gamma as f32 / 100.0,
        ],
        red_hue: (c.red_hue as f32 - 100.0) / 100.0,
    }
}

/// Faktoren je Kanal für die Farbwärme. Nur abschwächen, nie verstärken: So bleibt Weiß
/// unbeschnitten. Wärmer = weniger Blau (und etwas Grün), kühler = weniger Rot.
pub fn warmth_gain(warmth: u16) -> [f32; 3] {
    let w = (warmth as f32 - 100.0) / 100.0;
    if w >= 0.0 {
        [1.0, 1.0 - 0.4 * w, 1.0 - w]
    } else {
        [1.0 + w, 1.0 + 0.25 * w, 1.0]
    }
}

impl App {
    pub(super) fn model_id_of(&self, key: &str) -> Option<String> {
        self.device(key)
            .and_then(|d| d.info.model.as_ref())
            .map(|m| m.id.clone())
    }

    /// Farbausgleich, der für ein Display gilt.
    pub(super) fn fix_for(&self, key: &str) -> de_render::ColorFix {
        let model = self.model_id_of(key);
        fix_of(self.settings.color_for(key, model.as_deref()))
    }

    /// Ausgleich, der für ein Display gilt, an die Engine geben. Vorschau und Kacheln des
    /// gewählten Displays zeigen ihn mit.
    pub(super) fn send_color(&self, key: &str) {
        let _ = self.engine.send(Cmd::Color {
            key: key.to_string(),
            fix: self.fix_for(key),
        });
        if self.current_key().as_deref() == Some(key) {
            self.request_all_thumbs();
        }
    }

    /// Für alle bekannten Displays senden (nach jeder Geräteliste).
    pub(super) fn send_all_colors(&self) {
        for d in &self.devices {
            self.send_color(&d.info.key);
        }
    }

    /// Werte des gewählten Displays in den Dialog schreiben.
    pub(super) fn push_color(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Cc>();
        let key = self.current_key().unwrap_or_default();
        let model = self.current_model();
        let mid = model.as_ref().map(|m| m.id.clone());
        let c = self.settings.color_for(&key, mid.as_deref());
        g.set_red(c.red as f32);
        g.set_green(c.green as f32);
        g.set_blue(c.blue as f32);
        g.set_saturation(c.saturation as f32);
        g.set_gamma(c.gamma as f32);
        g.set_red_gamma(c.red_gamma as f32);
        g.set_green_gamma(c.green_gamma as f32);
        g.set_blue_gamma(c.blue_gamma as f32);
        g.set_warmth(c.warmth as f32);
        g.set_red_hue(c.red_hue as f32);
        g.set_uses_default(self.settings.display(&key).color.is_none());
        g.set_has_model_default(
            mid.as_ref()
                .is_some_and(|m| self.settings.model_colors.contains_key(m)),
        );
        let name = self
            .device(&key)
            .and_then(|d| info_label(&d.info))
            .unwrap_or_else(|| t("display.unknown"));
        g.set_display_name(name.into());
        g.set_model_name(
            model
                .map(|m| format!("{} {}", m.vendor, m.name))
                .unwrap_or_default()
                .into(),
        );
    }

    fn color_from_dialog(&self) -> ColorCorrection {
        let Some(w) = &self.window else {
            return ColorCorrection::default();
        };
        let g = w.global::<Cc>();
        let p = |v: f32| v.round().clamp(0.0, 200.0) as u16;
        ColorCorrection {
            red: p(g.get_red()),
            green: p(g.get_green()),
            blue: p(g.get_blue()),
            saturation: p(g.get_saturation()),
            gamma: p(g.get_gamma()),
            red_gamma: p(g.get_red_gamma()),
            green_gamma: p(g.get_green_gamma()),
            blue_gamma: p(g.get_blue_gamma()),
            warmth: p(g.get_warmth()),
            red_hue: p(g.get_red_hue()),
        }
        .clamped()
    }

    fn color_changed(&mut self) {
        let Some(key) = self.current_key() else {
            return;
        };
        self.settings.display_mut(&key).color = Some(self.color_from_dialog());
        self.schedule_save();
        self.send_color(&key);
        self.push_color();
        // Große Vorschau mit neuem Farbausgleich (schickt nichts ans Display).
        self.request_preview(None);
    }

    /// Schritt der Kalibrierung zeigen (1 Einleitung, 2–5 mit Testbild auf dem Display).
    fn calib_go(&mut self, step: i32) {
        let step = step.clamp(1, 5);
        if self.calib.is_none() {
            let Some(key) = self.current_key() else {
                return;
            };
            if self
                .device(&key)
                .and_then(|d| d.info.model.as_ref())
                .is_none()
            {
                self.show_toast(t("color.cal.no_display"));
                return;
            }
            let ds = self.settings.display(&key);
            self.calib = Some(Calib {
                key,
                prev_color: ds.color,
                prev_playlist: ds.playlist,
                prev_item: ds.last_item,
                step: 1,
            });
        }
        let Some(c) = &mut self.calib else { return };
        c.step = step;
        let key = c.key.clone();
        let preview = if step >= 2 {
            self.test_pattern(&key, 10 + step - 2)
                .and_then(|_| self.calib_preview(&key, (step - 2) as u32))
        } else {
            None
        };
        if let Some(w) = &self.window {
            let g = w.global::<Cc>();
            g.set_calib(step);
            if let Some(img) = preview {
                g.set_calib_preview(crate::editor::to_image(&img));
            }
        }
    }

    /// Testbild der Kalibrierung klein für das Fenster. Direkt in kleiner Größe gezeichnet:
    /// Verkleinert man das große Bild, bleiben von den feinen Linien nur die weißen übrig.
    fn calib_preview(&self, key: &str, kind: u32) -> Option<image::RgbaImage> {
        use de_devices::catalog::{Rect, Size};
        let model = self.device(key).and_then(|d| d.info.model.clone())?;
        let rot = self.display_rotation(key);
        let design = de_render::design_size(model.framebuffer, rot);
        let vis = de_render::visible_in_design(model.visible, model.framebuffer, rot);
        // Etwa so groß, wie die Vorschau im Fenster ist (580 × 120).
        let f = (580.0 / design.width as f32)
            .min(120.0 / design.height as f32)
            .min(1.0);
        let s = |v: u32| (v as f32 * f).round() as u32;
        let small = Size {
            width: s(design.width).max(1),
            height: s(design.height).max(1),
        };
        let (x, y) = (
            s(vis.x).min(small.width - 1),
            s(vis.y).min(small.height - 1),
        );
        let svis = Rect {
            x,
            y,
            width: s(vis.width).clamp(1, small.width - x),
            height: s(vis.height).clamp(1, small.height - y),
        };
        Some(de_render::patterns::calibration(small, svis, kind))
    }

    /// Kalibrierung beenden; mit `keep == false` gelten wieder die Werte von vorher.
    fn calib_end(&mut self, keep: bool) {
        let Some(c) = self.calib.take() else { return };
        if !keep {
            self.settings.display_mut(&c.key).color = c.prev_color;
            self.schedule_save();
            self.send_color(&c.key);
        }
        if c.step >= 2 {
            self.restore_content(&c.key, c.prev_playlist, c.prev_item);
        }
        if let Some(w) = &self.window {
            w.global::<Cc>().set_calib(0);
        }
        self.push_color();
        if keep {
            self.show_toast(t("color.cal.saved"));
        }
    }

    fn color_reset(&mut self) {
        let Some(key) = self.current_key() else {
            return;
        };
        self.settings.display_mut(&key).color = None;
        self.schedule_save();
        self.send_color(&key);
        self.push_color();
        // Große Vorschau mit neuem Farbausgleich (schickt nichts ans Display).
        self.request_preview(None);
    }

    /// Aktuelle Werte als Standard für das Modell; das Display folgt danach dem Standard.
    fn color_save_default(&mut self) {
        let Some(key) = self.current_key() else {
            return;
        };
        let Some(mid) = self.model_id_of(&key) else {
            return;
        };
        let c = self.color_from_dialog();
        self.settings.model_colors.insert(mid, c);
        self.settings.display_mut(&key).color = None;
        self.schedule_save();
        self.send_all_colors();
        self.push_color();
    }

    fn color_clear_default(&mut self) {
        let Some(key) = self.current_key() else {
            return;
        };
        let Some(mid) = self.model_id_of(&key) else {
            return;
        };
        self.settings.model_colors.remove(&mid);
        self.schedule_save();
        self.send_all_colors();
        self.push_color();
    }
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<Cc>();
    g.on_changed(|| {
        with_app(|a| a.color_changed());
    });
    g.on_reset(|| {
        with_app(|a| a.color_reset());
    });
    g.on_save_default(|| {
        with_app(|a| a.color_save_default());
    });
    g.on_clear_default(|| {
        with_app(|a| a.color_clear_default());
    });
    g.on_calib_go(|s| {
        with_app(|a| a.calib_go(s));
    });
    g.on_calib_done(|| {
        with_app(|a| a.calib_end(true));
    });
    g.on_calib_cancel(|| {
        with_app(|a| a.calib_end(false));
    });
}
