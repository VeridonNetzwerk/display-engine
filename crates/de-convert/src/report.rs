// SPDX-License-Identifier: GPL-3.0-or-later
//! Loss report: what was carried over, approximated, or lost from the foreign file.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// As in the original.
    Taken,
    /// Present, but looks somewhat different or behaves differently.
    Approx,
    /// Missing in the result.
    Lost,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Which element of the source (e.g. `CPU.PERCENTAGE.GRAPH` or `#3 Data CPULOAD`).
    pub element: String,
    pub status: Status,
    /// Rationale in German and English (empty for "carried over" without special circumstances).
    pub de: String,
    pub en: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub entries: Vec<Entry>,
    /// Notes about the whole theme (not tied to a single element).
    pub notes: Vec<(String, String)>,
    /// Font families that were neither installed nor findable (substituted), once each.
    pub fonts_missing: Vec<String>,
}

impl Report {
    pub fn push(&mut self, element: impl Into<String>, status: Status, de: &str, en: &str) {
        self.entries.push(Entry {
            element: element.into(),
            status,
            de: de.into(),
            en: en.into(),
        });
    }
    pub fn taken(&mut self, element: impl Into<String>) {
        self.push(element, Status::Taken, "", "");
    }
    pub fn approx(&mut self, element: impl Into<String>, de: &str, en: &str) {
        self.push(element, Status::Approx, de, en);
    }
    pub fn lost(&mut self, element: impl Into<String>, de: &str, en: &str) {
        self.push(element, Status::Lost, de, en);
    }
    pub fn note(&mut self, de: &str, en: &str) {
        let n = (de.to_string(), en.to_string());
        if !self.notes.contains(&n) {
            self.notes.push(n);
        }
    }

    /// (carried over, approximated, lost)
    pub fn counts(&self) -> (usize, usize, usize) {
        let c = |s| self.entries.iter().filter(|e| e.status == s).count();
        (c(Status::Taken), c(Status::Approx), c(Status::Lost))
    }

    /// As text, e.g. for the command line.
    pub fn to_text(&self, german: bool) -> String {
        let (t, a, l) = self.counts();
        let mut out = if german {
            format!("Übernommen: {t}, angenähert: {a}, verloren: {l}\n")
        } else {
            format!("Taken: {t}, approximated: {a}, lost: {l}\n")
        };
        for e in &self.entries {
            let tag = match (e.status, german) {
                (Status::Taken, true) => "übernommen",
                (Status::Approx, true) => "angenähert",
                (Status::Lost, true) => "verloren  ",
                (Status::Taken, false) => "taken     ",
                (Status::Approx, false) => "approx.   ",
                (Status::Lost, false) => "lost      ",
            };
            let why = if german { &e.de } else { &e.en };
            if why.is_empty() {
                out.push_str(&format!("  {tag}  {}\n", e.element));
            } else {
                out.push_str(&format!("  {tag}  {}: {why}\n", e.element));
            }
        }
        for (de, en) in &self.notes {
            out.push_str(&format!("  • {}\n", if german { de } else { en }));
        }
        out
    }
}
