// SPDX-License-Identifier: GPL-3.0-or-later
//! Routines: A profile applies automatically as long as a condition is met – within a time window
//! (on selected weekdays) or while a program is running. When the condition ends, whatever was
//! visible before comes back.
//!
//! This contains only the pure logic (which routine currently applies); applying it is done by the
//! app.

use crate::profiles::{Profiles, parse_time};
use serde::{Deserialize, Serialize};

/// All weekdays (bit 0 = Monday … bit 6 = Sunday).
pub const EVERY_DAY: u8 = 0b111_1111;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Trigger {
    /// From `from` to `to` (`HH:MM`). If `to` is earlier than `from`, the window spans midnight;
    /// the weekday then counts for the evening on which it begins. Equal times mean: the whole day.
    Time { from: String, to: String, days: u8 },
    /// As long as a window of this program is open (file name, e.g. `game.exe`).
    Program { exe: String },
    /// As long as music (or a video) is playing.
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
    /// Name of the profile that should apply.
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

/// Time and weekday for the check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    /// Minutes since midnight.
    pub minute: u32,
    /// 0 = Monday … 6 = Sunday.
    pub day: u8,
}

impl When {
    /// From Windows counting (0 = Sunday).
    pub fn from_sunday_first(minute: u32, weekday: u8) -> When {
        When {
            minute,
            day: (weekday % 7 + 6) % 7,
        }
    }
}

/// Normalize program name: without path, lowercase, with `.exe`.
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

/// Does `w` lie within the time window?
pub fn in_window(from: u32, to: u32, days: u8, w: When) -> bool {
    let day_on = |d: u8| days & (1 << (d % 7)) != 0;
    if from == to {
        return day_on(w.day);
    }
    if from < to {
        return day_on(w.day) && w.minute >= from && w.minute < to;
    }
    // Spanning midnight: in the evening from `from` (this day) or in the morning up to `to`
    // (previous day).
    (w.minute >= from && day_on(w.day)) || (w.minute < to && day_on((w.day + 6) % 7))
}

impl Routine {
    /// Is the routine complete and valid (otherwise it is skipped)?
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

/// Which routine currently applies? Program routines take precedence over time routines (a game is
/// more important than "in the evening"), then music, then times; otherwise the order of the list
/// decides.
/// `music`: is music currently playing?
/// `running`: file names of programs with an open window.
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

/// Does any enabled routine ask about music?
pub fn needs_music(routines: &[Routine]) -> bool {
    routines
        .iter()
        .any(|r| r.enabled && r.trigger == Trigger::Music)
}

/// Does any enabled routine need the list of running programs?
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
        // Friday 10 pm to Saturday 6 am
        assert!(in_window(22 * 60, 6 * 60, nur_freitag, at(23, 0, FR)));
        assert!(in_window(22 * 60, 6 * 60, nur_freitag, at(5, 59, SA)));
        assert!(!in_window(22 * 60, 6 * 60, nur_freitag, at(6, 0, SA)));
        // Friday morning belongs to Thursday evening – not selected.
        assert!(!in_window(22 * 60, 6 * 60, nur_freitag, at(3, 0, FR)));
        assert!(!in_window(22 * 60, 6 * 60, nur_freitag, at(21, 59, FR)));
        // Sunday 11 pm → Monday early morning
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
        let p = profiles(&["Night", "Game", "Abend"]);
        let r = vec![
            time("Abends", "Abend", "18:00", "23:00", EVERY_DAY),
            time("At night", "Night", "22:00", "06:00", EVERY_DAY),
            prog("Gaming", "Game", "game"),
        ];
        let game = vec!["explorer.exe".to_string(), "Game.exe".to_string()];
        assert_eq!(active(&r, &p, at(19, 0, MO), &[], false), Some(0));
        // both time windows: the upper one wins
        assert_eq!(active(&r, &p, at(22, 30, MO), &[], false), Some(0));
        assert_eq!(active(&r, &p, at(23, 30, MO), &[], false), Some(1));
        assert_eq!(active(&r, &p, at(22, 30, MO), &game, false), Some(2));
        // Music: before times, but behind programs
        let mut m = r.clone();
        m.push(Routine {
            trigger: Trigger::Music,
            ..time("Music", "Abend", "00:00", "00:00", EVERY_DAY)
        });
        assert_eq!(active(&m, &p, at(19, 0, MO), &[], true), Some(3));
        assert_eq!(active(&m, &p, at(19, 0, MO), &game, true), Some(2));
        assert_eq!(active(&m, &p, at(12, 0, MO), &[], false), None);
        assert_eq!(active(&r, &p, at(12, 0, MO), &[], false), None);
    }

    #[test]
    fn disabled_or_broken_routines_are_skipped() {
        let p = profiles(&["Night"]);
        let mut aus = time("Aus", "Night", "00:00", "00:00", EVERY_DAY);
        aus.enabled = false;
        let r = vec![
            aus,
            time("Ohne Profil", "Gelöscht", "00:00", "00:00", EVERY_DAY),
            time("Kaputt", "Night", "25:00", "06:00", EVERY_DAY),
            time("Keine Tage", "Night", "00:00", "00:00", 0),
            prog("Leer", "Night", " "),
        ];
        assert_eq!(active(&r, &p, at(12, 0, MO), &[" ".into()], false), None);
        assert!(!needs_programs(&r[..4]));
        assert!(needs_programs(&r));
    }

    #[test]
    fn routines_round_trip_in_profiles_file() {
        let dir = std::env::temp_dir().join(format!("de-rout-{}", std::process::id()));
        let mut p = profiles(&["Night"]);
        p.routines = vec![
            time("At night", "Night", "22:00", "06:00", 0b001_1111),
            prog("Gaming", "Night", "game.exe"),
        ];
        p.save(&dir).unwrap();
        let l = Profiles::load(&dir).value;
        assert_eq!(l.routines, p.routines);
        // Old file without routines remains readable.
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
