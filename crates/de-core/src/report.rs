// SPDX-License-Identifier: GPL-3.0-or-later
//! Test assistant report: what was tested on the device and what the user saw.
//!
//! Deliberately contains **no** serial number, no username and no paths. The report is only stored
//! or – if the user wants it – opened in the browser as a pre-filled GitHub issue. The user has to
//! submit it themselves.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Answer {
    /// Short name of the step, e.g. `colors`.
    pub step: String,
    pub question: String,
    pub answer: String,
    /// Did the user choose "looks correct"?
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DeviceReport {
    pub app_version: String,
    pub os: String,
    pub date: String,
    pub model_id: String,
    pub vendor: String,
    pub model_name: String,
    pub family: String,
    pub catalog_status: String,
    pub usb_id: String,
    pub firmware: String,
    pub framebuffer: String,
    pub rotation: u32,
    pub answers: Vec<Answer>,
    pub note: String,
}

impl DeviceReport {
    pub fn all_ok(&self) -> bool {
        !self.answers.is_empty() && self.answers.iter().all(|a| a.ok)
    }

    pub fn title(&self) -> String {
        let verdict = if self.all_ok() {
            "funktioniert"
        } else {
            "Problems"
        };
        format!(
            "Device test: {} {} ({}) – {verdict}",
            self.vendor, self.model_name, self.usb_id
        )
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn to_markdown(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("## {}\n\n", self.title()));
        s.push_str("| | |\n|---|---|\n");
        for (k, v) in [
            (
                "Model",
                format!("`{}` – {} {}", self.model_id, self.vendor, self.model_name),
            ),
            ("Driver", self.family.clone()),
            ("Catalog status", self.catalog_status.clone()),
            ("USB-Kennung", self.usb_id.clone()),
            ("Firmware", or_dash(&self.firmware)),
            ("Image memory", self.framebuffer.clone()),
            ("Installation position", format!("{}°", self.rotation)),
            ("Display Engine", self.app_version.clone()),
            ("System", self.os.clone()),
            ("Date", self.date.clone()),
        ] {
            s.push_str(&format!("| {k} | {} |\n", md_cell(&v)));
        }
        s.push_str("\n### Results\n\n");
        for a in &self.answers {
            let mark = if a.ok { "✅" } else { "❌" };
            s.push_str(&format!(
                "- {mark} **{}**  \n  Response: {}\n",
                md_inline(&a.question),
                md_inline(&a.answer)
            ));
        }
        if !self.note.trim().is_empty() {
            s.push_str("\n### Note\n\n");
            s.push_str(&quote(self.note.trim()));
            s.push('\n');
        }
        s.push_str("\n_Created with the Display Engine test wizard. Serial number intentionally omitted._\n");
        s
    }

    /// Address for a new GitHub issue with title and body. `repo` is
    /// `https://github.com/<owner>/<project>`. Texts that are too long get truncated;
    /// The full report is then available as a file.
    pub fn issue_url(&self, repo: &str) -> String {
        const MAX_BODY: usize = 6000;
        let mut body = self.to_markdown();
        if body.len() > MAX_BODY {
            let mut cut = MAX_BODY;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body.truncate(cut);
            body.push_str("\n\n… (truncated, full report as file)\n");
        }
        format!(
            "{}/issues/new?title={}&body={}&labels=ger%C3%A4tetest",
            repo.trim_end_matches('/'),
            percent_encode(&self.title()),
            percent_encode(&body)
        )
    }
}

fn or_dash(s: &str) -> String {
    if s.trim().is_empty() {
        "–".into()
    } else {
        s.to_string()
    }
}

/// Prevents text from the device from breaking the table.
fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn md_inline(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

fn quote(s: &str) -> String {
    s.lines().map(|l| format!("> {l}\n")).collect()
}

/// Percent encoding for query parameters (everything except `A–Z a–z 0–9 - _ . ~`).
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(ok: bool) -> DeviceReport {
        DeviceReport {
            app_version: "0.1.0".into(),
            os: "Windows x86_64".into(),
            date: "2026-11-29".into(),
            model_id: "turing-3.5-rev-a".into(),
            vendor: "Turing".into(),
            model_name: "Smart Screen 3,5\" (Rev. A)".into(),
            family: "turing_rev_a".into(),
            catalog_status: "unchecked".into(),
            usb_id: "1a86:5722".into(),
            firmware: "A|B".into(),
            framebuffer: "320×480".into(),
            rotation: 90,
            answers: vec![
                Answer {
                    step: "colors".into(),
                    question: "Farben richtig?".into(),
                    answer: "Ja".into(),
                    ok: true,
                },
                Answer {
                    step: "light".into(),
                    question: "Helligkeit?".into(),
                    answer: if ok { "Ja" } else { "Nein" }.into(),
                    ok,
                },
            ],
            note: "Zeile 1\nZeile 2".into(),
        }
    }

    #[test]
    fn markdown_has_results_and_no_serial() {
        let md = sample(false).to_markdown();
        assert!(md.contains("Problems"));
        assert!(md.contains("✅ **Farben richtig?**"));
        assert!(md.contains("❌ **Helligkeit?**"));
        assert!(md.contains("| Firmware | A\\|B |"));
        assert!(md.contains("> Zeile 1\n> Zeile 2"));
        assert!(sample(true).title().ends_with("funktioniert"));
        let json = sample(true).to_json();
        assert!(json.contains("\"model_id\": \"turing-3.5-rev-a\""));
        assert!(!json.contains("serial"));
    }

    #[test]
    fn issue_url_is_encoded_and_bounded() {
        let mut r = sample(true);
        r.note = "x".repeat(20_000);
        let url = r.issue_url("https://github.com/beispiel/display-engine/");
        assert!(url.starts_with(
            "https://github.com/beispiel/display-engine/issues/new?title=Device%20test%3A%20Turing"
        ));
        assert!(!url.contains(' ') && !url.contains('\n'));
        assert!(url.len() < 20_000, "{}", url.len());
        assert!(url.contains("truncated"));
        assert_eq!(percent_encode("a b&c=ä"), "a%20b%26c%3D%C3%A4");
    }
}
