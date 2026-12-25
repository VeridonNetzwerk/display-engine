//! Reihenfolge „Für dich“ in „Entdecken“: Geschmack (was man hat, gemerkt und bewertet hat),
//! Beliebtheit, Neuheit, etwas Zufall und eine Mischung, damit nicht fünfmal das Gleiche
//! nebeneinander steht. Alles wird nur auf diesem PC berechnet.

use std::collections::HashMap;

use de_ui::store::{Entry, detail_values, wilson};
use de_ui::terms;

/// Was die Reihenfolge über ein Theme und den Nutzer weiß.
#[derive(Default, Clone, Copy)]
pub(super) struct Signals {
    /// Eigene Haltung: > 0 installiert, gemerkt oder gemocht, < 0 abgelehnt.
    pub taste: f32,
    pub installed: bool,
    /// Passt zum gewählten Display.
    pub fits: bool,
    pub up: u32,
    pub down: u32,
    pub downloads: u64,
}

/// (Merkmal, Gewicht) eines Themes.
fn features(e: &Entry) -> Vec<(String, f32)> {
    let mut v = Vec::new();
    for (k, val) in &e.details {
        if k != "color" && k != "accent" {
            for x in detail_values(val) {
                v.push((format!("d:{}", terms::key(&x)), 3.0));
            }
        }
    }
    let mut cats = e.categories.clone();
    if cats.is_empty() && !e.category.is_empty() {
        cats.push(e.category.clone());
    }
    v.extend(cats.into_iter().map(|c| (format!("c:{c}"), 1.5)));
    if !e.author.is_empty() {
        v.push((format!("a:{}", e.author), 1.0));
    }
    v.extend(e.all_colors().into_iter().map(|c| (format!("f:{c}"), 0.7)));
    v.extend(e.tags.iter().map(|t| (format!("t:{}", terms::key(t)), 0.5)));
    v
}

/// Gleichmäßig verteilter Wert in 0..1 aus Kennung und Startwert (FNV-1a).
fn jitter(id: &str, seed: u64) -> f32 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for b in id.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Theme mit Signalen und Merkmalen.
type Candidate<'a> = (&'a Entry, Signals, Vec<(String, f32)>);

/// Platz jedes Themes (0 = ganz oben).
pub(super) fn rank(
    entries: &[Entry],
    signals: impl Fn(&Entry) -> Signals,
    seed: u64,
) -> HashMap<String, usize> {
    let all: Vec<Candidate> = entries
        .iter()
        .map(|e| (e, signals(e), features(e)))
        .collect();
    let mut liked: HashMap<&str, f32> = HashMap::new();
    for (_, s, f) in &all {
        if s.taste != 0.0 {
            for (name, _) in f {
                *liked.entry(name.as_str()).or_default() += s.taste;
            }
        }
    }
    let most = all.iter().map(|a| a.1.downloads).max().unwrap_or(0);
    let mut newest: Vec<&str> = entries.iter().map(|e| e.added.as_str()).collect();
    newest.sort_unstable_by(|a, b| b.cmp(a));
    let count = newest.len().max(1) as f32;

    let mut open: Vec<(f32, usize)> = all
        .iter()
        .enumerate()
        .map(|(i, (e, s, f))| {
            let sum: f32 = f
                .iter()
                .map(|(n, w)| w * liked.get(n.as_str()).copied().unwrap_or(0.0))
                .sum();
            let affinity = sum / (sum.abs() + 20.0);
            let loads = if most == 0 {
                0.0
            } else {
                (s.downloads as f32).ln_1p() / (most as f32).ln_1p()
            };
            let quality = 0.6 * wilson(s.up, s.down) as f32 + 0.4 * loads;
            // Position nach Datum; gleiche Daten zählen gleich.
            let older = newest.partition_point(|d| *d > e.added.as_str()) as f32;
            let fresh = (1.0 - older / count).powi(2);
            let mut score = quality + 1.6 * affinity + 0.8 * fresh + 0.7 * jitter(&e.id, seed);
            if s.fits {
                score += 0.3;
            }
            if s.installed {
                score -= 0.8;
            }
            if s.taste < 0.0 {
                score -= 2.0;
            }
            (score, i)
        })
        .collect();
    open.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

    // Mischen: wer den zuletzt gezeigten ähnelt, rutscht etwas nach hinten.
    let alike = |a: &[(String, f32)], b: &[(String, f32)]| -> f32 {
        a.iter()
            .filter(|x| b.iter().any(|y| y.0 == x.0))
            .map(|x| x.1 * 0.12)
            .sum::<f32>()
            .min(0.8)
    };
    let mut picked: Vec<usize> = Vec::with_capacity(open.len());
    while !open.is_empty() {
        let recent = &picked[picked.len().saturating_sub(3)..];
        // Nur unter den besten Übrigen wählen: schnell, und Gutes geht nicht verloren.
        let best = open
            .iter()
            .take(40)
            .enumerate()
            .map(|(k, &(score, i))| {
                let penalty: f32 = recent.iter().map(|&r| alike(&all[i].2, &all[r].2)).sum();
                (k, score - penalty)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map_or(0, |x| x.0);
        picked.push(open.remove(best).1);
    }
    picked
        .into_iter()
        .enumerate()
        .map(|(place, i)| (all[i].0.id.clone(), place))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(id: &str, anime: &str, added: &str) -> Entry {
        Entry {
            id: id.into(),
            categories: vec!["anime".into()],
            added: added.into(),
            details: [("anime".to_string(), anime.to_string())].into(),
            ..Default::default()
        }
    }

    fn order(e: &[Entry], s: impl Fn(&Entry) -> Signals) -> Vec<String> {
        let r = rank(e, s, 1);
        let mut v: Vec<&Entry> = e.iter().collect();
        v.sort_by_key(|x| r[&x.id]);
        v.iter().map(|x| x.id.clone()).collect()
    }

    #[test]
    fn taste_beats_newness_and_rejected_goes_last() {
        let all: Vec<Entry> = (0..12)
            .map(|i| theme(&format!("n{i}"), "Naruto", "2026-12-01"))
            .chain([
                theme("mine", "Frieren", "2026-01-01"),
                theme("same", "Frieren", "2026-01-01"),
                theme("no", "Bleach", "2026-12-20"),
            ])
            .collect();
        let v = order(&all, |e| Signals {
            taste: match e.id.as_str() {
                "mine" => 3.0,
                "no" => -3.0,
                _ => 0.0,
            },
            installed: e.id == "mine",
            ..Default::default()
        });
        assert!(v.iter().position(|x| x == "same") < Some(3), "{v:?}");
        assert_eq!(v.last().map(String::as_str), Some("no"));
    }

    #[test]
    fn similar_themes_are_spread_out() {
        // Vier gleiche sind beliebter als die vier anderen, trotzdem wird gemischt.
        let all: Vec<Entry> = (0..8)
            .map(|i| {
                let a = if i < 4 { "Naruto" } else { "Frieren" };
                theme(&format!("{}{i}", &a[..1]), a, "2026-12-01")
            })
            .collect();
        let v = order(&all, |e| Signals {
            downloads: if e.id.starts_with('N') { 30 } else { 5 },
            ..Default::default()
        });
        assert!(v[..4].iter().any(|x| x.starts_with('F')), "{v:?}");
    }
}
