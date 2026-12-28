// SPDX-License-Identifier: GPL-3.0-or-later
//! Follow-up query for displays that have never been checked with the display engine: "Does
//! everything look correct?" The answer is sent to the theme server without an account.

use super::*;
use crate::ask::ask;
use de_ui::store;

const DISCORD: &str = "https://discord.gg/CmCXZhAr59";
/// Only after the first image, so that there was time to look at it.
const WAIT: Duration = Duration::from_secs(60);

fn later(key: String) {
    Timer::single_shot(WAIT, move || {
        with_app(|a| a.check_feedback(key));
    });
}

/// Report as JSON for `POST /api/displays`; without serial number and paths.
fn answer_body(
    m: &Model,
    usb: Option<(u16, u16)>,
    firmware: &str,
    rotation: u32,
    ok: bool,
) -> String {
    serde_json::json!({
        "model": m.id,
        "ok": ok,
        "vendor": m.vendor,
        "name": m.name,
        "family": format!("{:?}", m.family),
        "usb": usb.map(|(v, p)| format!("{v:04x}:{p:04x}")).unwrap_or_default(),
        "firmware": firmware,
        "framebuffer": format!("{}x{}", m.framebuffer.width, m.framebuffer.height),
        "rotation": rotation,
        "app": env!("CARGO_PKG_VERSION"),
        "os": format!("Windows ({})", std::env::consts::ARCH),
    })
    .to_string()
}

impl App {
    /// The model from `key`, if there is still something to ask about it.
    fn untested(&self, key: &str) -> Option<&Model> {
        let d = self.device(key)?;
        let m = d.info.model.as_ref()?;
        (!d.info.is_virtual
            && m.status != Status::Bestaetigt
            && !self.settings.display_asked.contains(&m.id))
        .then_some(m)
    }

    pub(super) fn plan_feedback(&mut self, key: &str) {
        if self.untested(key).is_some() && self.feedback_planned.insert(key.to_string()) {
            later(key.to_string());
        }
    }

    fn check_feedback(&mut self, key: String) {
        let Some(id) = self.untested(&key).map(|m| m.id.clone()) else {
            return;
        };
        std::thread::spawn(move || {
            // Without network or with an old server: stay silent, try again at the next start.
            let url = format!("{}/api/displays?model={id}", store::share_url());
            let wanted = store::request("GET", &url, &[], None, 4096).is_ok_and(|(status, out)| {
                status == 200
                    && serde_json::from_slice::<serde_json::Value>(&out)
                        .is_ok_and(|v| v["ask"] == true)
            });
            if wanted {
                post(move |a| a.ask_feedback(key));
            }
        });
    }

    fn ask_feedback(&mut self, key: String) {
        let Some(name) = self
            .untested(&key)
            .map(|m| format!("{} {}", m.vendor, m.name))
        else {
            return;
        };
        // In the info area or with an open question: ask once more later.
        let Some(w) = self
            .window
            .as_ref()
            .filter(|w| w.window().is_visible() && !w.global::<crate::Ask>().get_open())
        else {
            later(key);
            return;
        };
        let buttons = [t("fb.yes"), t("fb.no")];
        ask(
            w,
            &t("fb.title"),
            &tf("fb.text", &[("name", &name)]),
            &buttons,
            false,
            move |i| {
                with_app(|a| a.send_feedback(key, i == 0));
            },
        );
    }

    fn send_feedback(&mut self, key: String, ok: bool) {
        let Some(m) = self.untested(&key) else { return };
        let d = self.device(&key);
        let body = answer_body(
            m,
            d.and_then(|d| d.info.usb_id),
            d.and_then(|d| d.firmware.as_deref()).unwrap_or_default(),
            self.display_rotation(&key).degrees(),
            ok,
        );
        let id = m.id.clone();
        self.settings.display_asked.push(id);
        self.schedule_save();
        std::thread::spawn(move || {
            let url = format!("{}/api/displays", store::share_url());
            let headers = [("Content-Type", "application/json")];
            if let Err(e) = store::request("POST", &url, &headers, Some(body.as_bytes()), 4096) {
                eprintln!("Display-Rückmeldung: {e}");
            }
        });
        let Some(w) = &self.window else { return };
        if ok {
            self.show_toast(t("fb.thanks"));
        } else {
            let buttons = [t("fb.discord"), t("fb.later")];
            ask(
                w,
                &t("fb.help_title"),
                &t("fb.help_text"),
                &buttons,
                false,
                |i| {
                    if i == 0 {
                        super::help::open_external(DISCORD);
                    }
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_names_model_and_usb() {
        let c = de_devices::catalog::Catalog::builtin();
        let m = &c.models()[0];
        let v: serde_json::Value =
            serde_json::from_str(&answer_body(m, Some((0x1cbe, 0x92)), "1.0", 90, false)).unwrap();
        assert_eq!(v["model"], m.id.as_str());
        assert_eq!(v["usb"], "1cbe:0092");
        assert_eq!(v["ok"], false);
    }
}
