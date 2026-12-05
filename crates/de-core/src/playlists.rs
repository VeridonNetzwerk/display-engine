// SPDX-License-Identifier: GPL-3.0-or-later
//! Playlists: Bibliothekseinträge nacheinander, jeder für eine feste Zeit.

use crate::store::{self, Loaded, StoreError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Kürzeste und längste Anzeigedauer je Eintrag in Sekunden.
pub const MIN_SECONDS: u32 = 5;
pub const MAX_SECONDS: u32 = 24 * 60 * 60;
pub const DEFAULT_SECONDS: u32 = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Bibliotheks-Nummer.
    pub item: u64,
    #[serde(default = "default_seconds")]
    pub seconds: u32,
}

fn default_seconds() -> u32 {
    DEFAULT_SECONDS
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlists {
    pub next_id: u64,
    pub lists: Vec<Playlist>,
}

impl Playlists {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("playlists.toml")
    }

    pub fn load(dir: &Path) -> Loaded<Playlists> {
        let mut l: Loaded<Playlists> = store::load(&Self::file(dir));
        let v = &mut l.value;
        for p in &mut v.lists {
            for e in &mut p.entries {
                e.seconds = e.seconds.clamp(MIN_SECONDS, MAX_SECONDS);
            }
        }
        let max = v.lists.iter().map(|p| p.id).max().unwrap_or(0);
        v.next_id = v.next_id.max(max + 1);
        l
    }

    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&Self::file(dir), self)
    }

    pub fn get(&self, id: u64) -> Option<&Playlist> {
        self.lists.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Playlist> {
        self.lists.iter_mut().find(|p| p.id == id)
    }

    /// Sucht nach Nummer oder Name (ohne Groß-/Kleinschreibung).
    pub fn find(&self, query: &str) -> Option<&Playlist> {
        let q = query.trim();
        if let Ok(id) = q.parse::<u64>()
            && let Some(p) = self.get(id)
        {
            return Some(p);
        }
        self.lists
            .iter()
            .find(|p| p.name.to_lowercase() == q.to_lowercase())
    }

    /// Neue, leere Playlist mit freiem Namen (`base`, `base 2`, …).
    pub fn create(&mut self, base: &str) -> u64 {
        let base = if base.trim().is_empty() {
            "Playlist"
        } else {
            base.trim()
        };
        let mut name = base.to_string();
        let mut n = 2;
        while self.lists.iter().any(|p| p.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        self.next_id = self.next_id.max(1);
        let id = self.next_id;
        self.next_id += 1;
        self.lists.push(Playlist {
            id,
            name,
            shuffle: false,
            entries: Vec::new(),
        });
        id
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.lists.len();
        self.lists.retain(|p| p.id != id);
        self.lists.len() != before
    }

    /// Entfernt einen gelöschten Bibliothekseintrag aus allen Playlists.
    pub fn forget_item(&mut self, item: u64) -> bool {
        let mut changed = false;
        for p in &mut self.lists {
            let before = p.entries.len();
            p.entries.retain(|e| e.item != item);
            changed |= p.entries.len() != before;
        }
        changed
    }
}

impl Playlist {
    pub fn add(&mut self, item: u64, seconds: u32) {
        self.entries.push(Entry {
            item,
            seconds: seconds.clamp(MIN_SECONDS, MAX_SECONDS),
        });
    }

    /// Verschiebt Eintrag `i` um `delta` Plätze. `false`, wenn es nicht geht.
    pub fn move_entry(&mut self, i: usize, delta: i32) -> bool {
        let j = i as i64 + delta as i64;
        if i >= self.entries.len() || j < 0 || j as usize >= self.entries.len() {
            return false;
        }
        let e = self.entries.remove(i);
        self.entries.insert(j as usize, e);
        true
    }

    /// Gesamtdauer in Sekunden.
    pub fn total_seconds(&self) -> u64 {
        self.entries.iter().map(|e| e.seconds as u64).sum()
    }
}

/// Reihenfolge für einen Durchlauf. Mit `shuffle` gemischt (einfacher Zufall aus `seed`),
/// dabei nie derselbe Eintrag zweimal hintereinander über die Rundengrenze, wenn es mehr als
/// einen gibt.
pub fn order(len: usize, shuffle: bool, seed: u64, avoid_first: Option<usize>) -> Vec<usize> {
    let mut v: Vec<usize> = (0..len).collect();
    if !shuffle || len < 2 {
        return v;
    }
    let mut s = seed | 1;
    for i in (1..len).rev() {
        // xorshift64
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let j = (s % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
    if avoid_first == Some(v[0]) {
        v.swap(0, 1);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_find_move_forget() {
        let mut p = Playlists::default();
        let a = p.create("Abend");
        let b = p.create("Abend");
        assert_ne!(a, b);
        assert_eq!(p.get(b).unwrap().name, "Abend 2");
        assert_eq!(p.find("abend").unwrap().id, a);
        assert_eq!(p.find(&b.to_string()).unwrap().id, b);
        let l = p.get_mut(a).unwrap();
        l.add(7, 1);
        l.add(8, 999_999);
        l.add(9, 30);
        assert_eq!(l.entries[0].seconds, MIN_SECONDS);
        assert_eq!(l.entries[1].seconds, MAX_SECONDS);
        assert!(l.move_entry(2, -2));
        assert_eq!(
            l.entries.iter().map(|e| e.item).collect::<Vec<_>>(),
            [9, 7, 8]
        );
        assert!(!l.move_entry(0, -1));
        assert!(p.forget_item(7));
        assert_eq!(p.get(a).unwrap().entries.len(), 2);
        assert!(p.remove(b));
        assert!(p.get(b).is_none());
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("de-pl-{}", std::process::id()));
        let mut p = Playlists::default();
        let id = p.create("Test");
        p.get_mut(id).unwrap().add(3, 20);
        p.save(&dir).unwrap();
        let l = Playlists::load(&dir).value;
        assert_eq!(l.get(id).unwrap().entries[0].item, 3);
        assert!(l.next_id > id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shuffle_is_a_permutation() {
        for seed in 0..50 {
            let o = order(6, true, seed, Some(2));
            let mut s = o.clone();
            s.sort();
            assert_eq!(s, [0, 1, 2, 3, 4, 5]);
            assert_ne!(o[0], 2);
        }
        assert_eq!(order(3, false, 1, None), [0, 1, 2]);
        assert_eq!(order(1, true, 1, Some(0)), [0]);
    }
}
