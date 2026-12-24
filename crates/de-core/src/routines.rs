// SPDX-License-Identifier: GPL-3.0-or-later
//! Routinen: Ein Profil gilt automatisch, solange eine Bedingung erfüllt ist – in einem
//! Zeitfenster (an gewählten Wochentagen) oder solange ein Programm läuft. Endet die
//! Bedingung, kommt zurück, was vorher zu sehen war.
//!
//! Hier steht nur die reine Logik (welche Routine gilt gerade); das Anwenden macht die App.

use crate::profiles::{Profiles, parse_time};
use serde::{Deserialize, Serialize};

/// Alle Wochentage (Bit 0 = Montag … Bit 6 = Sonntag).
pub const EVERY_DAY: u8 = 0b111_1111;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Trigger {
    /// Von `from` bis `to` (`HH:MM`). Ist `to` früher als `from`, geht das Fenster über
    /// Mitternacht; der Wochentag zählt dann für den Abend, an dem es beginnt. Gleiche
    /// Zeiten bedeuten: den ganzen Tag.
    Time { from: String, to: String, days: u8 },
    /// Solange ein Fenster dieses Programms offen ist (Dateiname, z. B. `game.exe`).
    Program { exe: String },
    /// Solange Musik (oder ein Video) läuft.
    Music,
}

impl Default for Trigger {
    fn default() -> Self {
        Trigger::Time {
            from: "22:00".into(),
            to: "07:00".into(),
            days: EVERY_DAY,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Routine {
    pub name: String,
    pub enabled: bool,
    /// Name des Profils, das gelten soll.
    pub profile: String,
    pub trigger: Trigger,
}

impl Default for Routine {
    fn default() -> Self {
        Routine {
            name: String::new(),
            enabled: true,
            profile: String::new(),
            trigger: Trigger::default(),
        }
    }
}

/// Uhrzeit und Wochentag für die Prüfung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    /// Minuten seit Mitternacht.
    pub minute: u32,
    /// 0 = Montag … 6 = Sonntag.
    pub day: u8,
}

impl When {
    /// Aus Windows-Zählung (0 = Sonntag).
    pub fn from_sunday_first(minute: u32, weekday: u8) -> When {
        When {
            minute,
            day: (weekday % 7 + 6) % 7,
        }
    }
}

/// Programmname vereinheitlichen: ohne Pfad, klein, mit `.exe`.
pub fn normalize_exe(s: &str) -> String {
    let s = s.trim().trim_matches('"');
    let s = s
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(s)
        .trim()
        .to_lowercase();
    if s.is_empty() || s.ends_with(".exe") {
        s
    } else {
        format!("{s}.exe")
    }
}

/// Liegt `w` im Zeitfenster?
pub fn in_window(from: u32, to: u32, days: u8, w: When) -> bool {
    let day_on = |d: u8| days & (1 << (d % 7)) != 0;
    if from == to {
        return day_on(w.day);
    }
    if from < to {
        return day_on(w.day) && w.minute >= from && w.minute < to;
    }
    // Über Mitternacht: abends ab `from` (dieser Tag) oder morgens bis `to` (Vortag).
    (w.minute >= from && day_on(w.day)) || (w.minute < to && day_on((w.day + 6) % 7))
}

impl Routine {
    /// Ist die Routine vollständig und gültig (sonst wird sie übersprungen)?
    pub fn valid(&self, profiles: &Profiles) -> bool {
        if profiles.find(&self.profile).is_none() {
            return false;
        }
        match &self.trigger {
            Trigger::Time { from, to, days } => {
                parse_time(from).is_some() && parse_time(to).is_some() && days & EVERY_DAY != 0
            }
            Trigger::Program { exe } => !normalize_exe(exe).is_empty(),
            Trigger::Music => true,
        }
    }

    fn matches(&self, w: When, running: &[String], music: bool) -> bool {
        match &self.trigger {
            Trigger::Time { from, to, days } => match (parse_time(from), parse_time(to)) {
                (Some(f), Some(t)) => in_window(f, t, *days, w),
                _ => false,
            },
            Trigger::Program { exe } => {
                let e = normalize_exe(exe);
                running.iter().any(|r| normalize_exe(r) == e)
            }
            Trigger::Music => music,
        }
    }
}

/// Welche Routine gilt gerade? Programm-Routinen gehen vor Zeit-Routinen (ein Spiel ist
/// wichtiger als „abends“), dann Musik, dann Zeiten; sonst entscheidet die Reihenfolge der Liste.
/// `music`: läuft gerade Musik?
/// `running`: Dateinamen der Programme mit offenem Fenster.
pub fn active(
    routines: &[Routine],
    profiles: &Profiles,
    w: When,
    running: &[String],
    music: bool,
) -> Option<usize> {
    let ok = |r: &Routine| r.enabled && r.valid(profiles) && r.matches(w, running, music);
    let rank = |r: &Routine| match r.trigger {
        Trigger::Program { .. } => 0,
        Trigger::Music => 1,
        Trigger::Time { .. } => 2,
    };
    routines
        .iter()
        .enumerate()
        .filter(|(_, r)| ok(r))
        .min_by_key(|(i, r)| (rank(r), *i))
        .map(|(i, _)| i)
}

/// Fragt irgendeine eingeschaltete Routine nach Musik?
pub fn needs_music(routines: &[Routine]) -> bool {
    routines
        .iter()
        .any(|r| r.enabled && r.trigger == Trigger::Music)
}

/// Braucht irgendeine eingeschaltete Routine die Liste der laufenden Programme?
pub fn needs_programs(routines: &[Routine]) -> bool {
    routines
        .iter()
        .any(|r| r.enabled && matches!(r.trigger, Trigger::Program { .. }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Profile;

    const MO: u8 = 0;
    const FR: u8 = 4;
    const SA: u8 = 5;
    const SO: u8 = 6;

    fn at(h: u32, m: u32, day: u8) -> When {
        When {
            minute: h * 60 + m,
            day,
        }
    }

    fn profiles(names: &[&str]) -> Profiles {
        let mut p = Profiles::default();
        for n in names {
            p.put(Profile {
                name: (*n).into(),
                ..Default::default()
            });
        }
        p
    }

    fn time(name: &str, profile: &str, from: &str, to: &str, days: u8) -> Routine {
        Routine {
            name: name.into(),
            enabled: true,
            profile: profile.into(),
            trigger: Trigger::Time {
                from: from.into(),
                to: to.into(),
                days,
            },
        }
    }

    fn prog(name: &str, profile: &str, exe: &str) -> Routine {
        Routine {
            name: name.into(),
            enabled: true,
            profile: profile.into(),
            trigger: Trigger::Program { exe: exe.into() },
        }
    }

    #[test]
    fn weekday_from_windows() {
        assert_eq!(When::from_sunday_first(0, 0).day, SO);
        assert_eq!(When::from_sunday_first(0, 1).day, MO);
        assert_eq!(When::from_sunday_first(0, 6).day, SA);
    }

    #[test]
    fn simple_window() {
        let werktags = 0b001_1111;
        assert!(in_window(8 * 60, 17 * 60, werktags, at(8, 0, MO)));
        assert!(in_window(8 * 60, 17 * 60, werktags, at(16, 59, FR)));
        assert!(!in_window(8 * 60, 17 * 60, werktags, at(17, 0, FR)));
        assert!(!in_window(8 * 60, 17 * 60, werktags, at(7, 59, MO)));
        assert!(!in_window(8 * 60, 17 * 60, werktags, at(12, 0, SA)));
    }

    #[test]
    fn overnight_window_counts_for_the_starting_evening() {
        let nur_freitag = 1 << FR;
        // Freitag 22 Uhr bis Samstag 6 Uhr
        assert!(in_window(22 * 60, 6 * 60, nur_freitag, at(23, 0, FR)));
        assert!(in_window(22 * 60, 6 * 60, nur_freitag, at(5, 59, SA)));
        assert!(!in_window(22 * 60, 6 * 60, nur_freitag, at(6, 0, SA)));
        // Freitagmorgen gehört zum Donnerstagabend – nicht gewählt.
        assert!(!in_window(22 * 60, 6 * 60, nur_freitag, at(3, 0, FR)));
        assert!(!in_window(22 * 60, 6 * 60, nur_freitag, at(21, 59, FR)));
        // Sonntag 23 Uhr → Montag früh
        assert!(in_window(23 * 60, 60, 1 << SO, at(0, 30, MO)));
    }

    #[test]
    fn same_times_mean_whole_day() {
        assert!(in_window(0, 0, 1 << SA, at(13, 0, SA)));
        assert!(!in_window(0, 0, 1 << SA, at(13, 0, SO)));
    }

    #[test]
    fn exe_names() {
        assert_eq!(normalize_exe("C:\\Games\\Foo.EXE"), "foo.exe");
        assert_eq!(normalize_exe(" obs64 "), "obs64.exe");
        assert_eq!(normalize_exe("\"C:/x/y.exe\""), "y.exe");
        assert_eq!(normalize_exe("  "), "");
    }

    #[test]
    fn program_beats_time_and_list_order_decides() {
        let p = profiles(&["Nacht", "Spiel", "Abend"]);
        let r = vec![
            time("Abends", "Abend", "18:00", "23:00", EVERY_DAY),
            time("Nachts", "Nacht", "22:00", "06:00", EVERY_DAY),
            prog("Zocken", "Spiel", "game"),
        ];
        let game = vec!["explorer.exe".to_string(), "Game.exe".to_string()];
        assert_eq!(active(&r, &p, at(19, 0, MO), &[], false), Some(0));
        // beide Zeitfenster: das obere gewinnt
        assert_eq!(active(&r, &p, at(22, 30, MO), &[], false), Some(0));
        assert_eq!(active(&r, &p, at(23, 30, MO), &[], false), Some(1));
        assert_eq!(active(&r, &p, at(22, 30, MO), &game, false), Some(2));
        // Musik: vor Zeiten, aber hinter Programmen
        let mut m = r.clone();
        m.push(Routine {
            trigger: Trigger::Music,
            ..time("Musik", "Abend", "00:00", "00:00", EVERY_DAY)
        });
        assert_eq!(active(&m, &p, at(19, 0, MO), &[], true), Some(3));
        assert_eq!(active(&m, &p, at(19, 0, MO), &game, true), Some(2));
        assert_eq!(active(&m, &p, at(12, 0, MO), &[], false), None);
        assert_eq!(active(&r, &p, at(12, 0, MO), &[], false), None);
    }

    #[test]
    fn disabled_or_broken_routines_are_skipped() {
        let p = profiles(&["Nacht"]);
        let mut aus = time("Aus", "Nacht", "00:00", "00:00", EVERY_DAY);
        aus.enabled = false;
        let r = vec![
            aus,
            time("Ohne Profil", "Gelöscht", "00:00", "00:00", EVERY_DAY),
            time("Kaputt", "Nacht", "25:00", "06:00", EVERY_DAY),
            time("Keine Tage", "Nacht", "00:00", "00:00", 0),
            prog("Leer", "Nacht", " "),
        ];
        assert_eq!(active(&r, &p, at(12, 0, MO), &[" ".into()], false), None);
        assert!(!needs_programs(&r[..4]));
        assert!(needs_programs(&r));
    }

    #[test]
    fn routines_round_trip_in_profiles_file() {
        let dir = std::env::temp_dir().join(format!("de-rout-{}", std::process::id()));
        let mut p = profiles(&["Nacht"]);
        p.routines = vec![
            time("Nachts", "Nacht", "22:00", "06:00", 0b001_1111),
            prog("Zocken", "Nacht", "game.exe"),
        ];
        p.save(&dir).unwrap();
        let l = Profiles::load(&dir).value;
        assert_eq!(l.routines, p.routines);
        // Alte Datei ohne Routinen bleibt lesbar.
        std::fs::write(
            Profiles::file(&dir),
            "[[list]]\nname = \"A\"\n[list.displays]\n",
        )
        .unwrap();
        let old = Profiles::load(&dir).value;
        assert!(old.routines.is_empty());
        assert_eq!(old.list[0].name, "A");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
