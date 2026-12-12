// SPDX-License-Identifier: GPL-3.0-or-later
//! Verlustbericht: Was aus der fremden Datei übernommen, angenähert oder verloren wurde.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Wie im Original.
    Taken,
    /// Da, sieht aber etwas anders aus oder verhält sich anders.
    Approx,
    /// Fehlt im Ergebnis.
    Lost,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Welches Element der Quelle (z. B. `CPU.PERCENTAGE.GRAPH` oder `#3 Data CPULOAD`).
    pub element: String,
    pub status: Status,
    /// Begründung auf Deutsch und Englisch (leer bei „übernommen“ ohne Besonderheit).
    pub de: String,
    pub en: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub entries: Vec<Entry>,
    /// Hinweise zum ganzen Theme (nicht an ein Element gebunden).
    pub notes: Vec<(String, String)>,
    /// Schriftfamilien, die weder installiert noch auffindbar waren (ersetzt), je einmal.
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

    /// (übernommen, angenähert, verloren)
    pub fn counts(&self) -> (usize, usize, usize) {
        let c = |s| self.entries.iter().filter(|e| e.status == s).count();
        (c(Status::Taken), c(Status::Approx), c(Status::Lost))
    }

    /// Als Text, z. B. für die Kommandozeile.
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
