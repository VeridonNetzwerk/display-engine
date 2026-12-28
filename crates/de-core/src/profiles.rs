// SPDX-License-Identifier: GPL-3.0-or-later
//! Profile: what each display shows (library entry) and how bright it is. A profile can be applied
//! manually, via the command line, or daily at a given time.

use crate::store::{self, Loaded, StoreError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileDisplay {
    /// Library entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Apply daily at this time, `HH:MM`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// Per display identifier.
    pub displays: BTreeMap<String, ProfileDisplay>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub list: Vec<Profile>,
    /// Routines: apply a profile automatically by time or running program.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub routines: Vec<crate::routines::Routine>,
}

/// `HH:MM` (also `H:MM`) → minutes since midnight.
pub fn parse_time(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn format_time(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

impl Profiles {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("profiles.toml")
    }

    pub fn load(dir: &Path) -> Loaded<Profiles> {
        let mut l: Loaded<Profiles> = store::load(&Self::file(dir));
        for p in &mut l.value.list {
            // Do not silently ignore invalid times.
            p.at = p.at.as_deref().and_then(parse_time).map(format_time);
            for d in p.displays.values_mut() {
                d.brightness = d.brightness.map(|b| b.min(100));
            }
        }
        l
    }

    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&Self::file(dir), self)
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        let n = name.trim().to_lowercase();
        self.list.iter().position(|p| p.name.to_lowercase() == n)
    }

    /// Stores a profile; entries with the same name are replaced (time is preserved).
    pub fn put(&mut self, mut p: Profile) -> usize {
        match self.find(&p.name) {
            Some(i) => {
                if p.at.is_none() {
                    p.at = self.list[i].at.clone();
                }
                self.list[i] = p;
                i
            }
            None => {
                self.list.push(p);
                self.list.len() - 1
            }
        }
    }

    /// Profiles whose time lies in `(after, now]` (minutes since midnight). Across midnight, the
    /// remainder of the previous day also counts. The last one wins.
    pub fn due(&self, after: u32, now: u32) -> Option<usize> {
        let inside = |t: u32| {
            if after <= now {
                t > after && t <= now
            } else {
                t > after || t <= now
            }
        };
        let mut best: Option<(u32, usize)> = None;
        for (i, p) in self.list.iter().enumerate() {
            let Some(t) = p.at.as_deref().and_then(parse_time) else {
                continue;
            };
            if inside(t) {
                // Distance backwards from `now`: smallest = most recently due.
                let back = (now + 1440 - t) % 1440;
                if best.is_none_or(|(b, _)| back < b) {
                    best = Some((back, i));
                }
            }
        }
        best.map(|(_, i)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prof(name: &str, at: Option<&str>) -> Profile {
        Profile {
            name: name.into(),
            at: at.map(Into::into),
            displays: BTreeMap::new(),
        }
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("07:30"), Some(450));
        assert_eq!(parse_time("7:05"), Some(425));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("12:60"), None);
        assert_eq!(parse_time("abc"), None);
        assert_eq!(format_time(425), "07:05");
    }

    #[test]
    fn due_profiles() {
        let mut p = Profiles::default();
        p.put(prof("Morgen", Some("07:00")));
        p.put(prof("Abend", Some("19:30")));
        p.put(prof("Ohne", None));
        assert_eq!(p.due(419, 420), Some(0));
        assert_eq!(p.due(420, 421), None);
        // Program did not run from 18 to 20 o'clock: evening is due.
        assert_eq!(p.due(18 * 60, 20 * 60), Some(1));
        // Across midnight, both due: the later one (morning) wins.
        assert_eq!(p.due(19 * 60, 8 * 60), Some(0));
        assert_eq!(p.due(600, 600), None);
    }

    #[test]
    fn put_replaces_by_name_and_keeps_time() {
        let mut p = Profiles::default();
        p.put(prof("Abend", Some("19:30")));
        let i = p.put(prof("abend", None));
        assert_eq!(i, 0);
        assert_eq!(p.list.len(), 1);
        assert_eq!(p.list[0].at.as_deref(), Some("19:30"));
    }

    #[test]
    fn save_and_load_drops_bad_time() {
        let dir = std::env::temp_dir().join(format!("de-prof-{}", std::process::id()));
        let mut p = Profiles::default();
        let mut a = prof("A", Some("25:00"));
        a.displays.insert(
            "virtual:turzx-9.2-usb".into(),
            ProfileDisplay {
                item: Some(4),
                brightness: Some(200),
            },
        );
        p.put(a);
        p.save(&dir).unwrap();
        let l = Profiles::load(&dir).value;
        assert_eq!(l.list[0].at, None);
        let d = &l.list[0].displays["virtual:turzx-9.2-usb"];
        assert_eq!(d.item, Some(4));
        assert_eq!(d.brightness, Some(100));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
