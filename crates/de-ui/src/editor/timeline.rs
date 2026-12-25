// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeitleiste des Editors. Solange sie offen ist, zeigt der Editor die Ebenen so, wie sie zur
//! gewählten Zeit aussehen; mit „Aufnahme“ wird jede Änderung an Lage, Größe, Drehung oder
//! Deckkraft zu einem Schlüsselbild.

use super::*;
use crate::EdTrack;
use de_theme::anim::{self, Ease};
use de_theme::model::LayerEntry;

/// Schlüsselbilder liegen auf diesem Raster (Sekunden).
const STEP: f32 = 0.05;

#[derive(Default)]
pub(super) struct Timeline {
    pub open: bool,
    pub record: bool,
    pub time: f32,
    pub playing: bool,
    /// Zeitpunkt, zu dem das Abspielen bei 0 begonnen hätte.
    from: Option<Instant>,
    /// Die unveränderten Ebenen, solange gerade an den gezeigten gearbeitet wird.
    pub base: Option<Vec<LayerEntry>>,
}

fn snap(t: f32, max: f32) -> f32 {
    ((t / STEP).round() * STEP).clamp(0.0, max)
}

impl Editor {
    /// Aufnahme: Änderungen werden zu Schlüsselbildern.
    pub(super) fn recording(&self) -> bool {
        self.tl.open && self.tl.record
    }

    /// Die Ebene, wie sie gerade zu sehen ist.
    pub(super) fn seen(&self, l: &LayerEntry) -> LayerEntry {
        if self.tl.open {
            anim::pose(l, self.tl.time)
        } else {
            l.clone()
        }
    }

    /// Uhr für Animationen: bei offener Zeitleiste die gewählte Zeit.
    pub(super) fn preview_secs(&self) -> f64 {
        if self.tl.open {
            self.tl.time as f64
        } else {
            self.started.elapsed().as_secs_f64()
        }
    }

    /// Stand für „Rückgängig“ festhalten (nie den gerade gezeigten Zwischenstand).
    pub(super) fn history(
        &mut self,
        mut before: de_theme::Theme,
        sel: Option<usize>,
        key: Option<&str>,
    ) {
        if let Some(base) = &self.tl.base
            && base.len() == before.layers.len()
        {
            before.layers = base.clone();
        }
        self.hist.record(&before, sel, key);
    }

    /// Führt eine Änderung an Lage oder Aussehen so aus, wie man sie sieht: bei offener
    /// Zeitleiste an den Ebenen zur gewählten Zeit, danach zurückgerechnet. `f` darf keine
    /// Ebenen hinzufügen, löschen oder umsortieren.
    pub fn posed(&mut self, w: &AppWindow, f: impl FnOnce(&mut Self, &AppWindow)) {
        if !self.tl.open || self.tl.base.is_some() || self.pkg().is_none() {
            return f(self, w);
        }
        self.tl.playing = false;
        let (t, record) = (self.tl.time, self.tl.record);
        let Some(p) = self.pkg_mut() else { return };
        let base = p.theme.layers.clone();
        let shown: Vec<LayerEntry> = base.iter().map(|l| anim::pose(l, t)).collect();
        p.theme.layers = shown.clone();
        self.tl.base = Some(base);
        f(self, w);
        let Some(base) = self.tl.base.take() else {
            return;
        };
        if let Some(p) = self.pkg_mut()
            && p.theme.layers.len() == base.len()
        {
            for (i, l) in p.theme.layers.iter_mut().enumerate() {
                *l = anim::merge(&base[i], &shown[i], l, t, record);
            }
        }
        self.push_timeline(w);
    }

    fn duration(&self) -> f32 {
        self.pkg().map_or(4.0, |p| p.theme.canvas.duration)
    }

    /// Nach einem Zeitwechsel: Bild, Rahmen und Werte neu zeigen.
    fn tl_show(&mut self, w: &AppWindow) {
        self.redraw(w);
        self.push_sel(w);
        self.push_fields(w);
        self.push_timeline(w);
    }

    pub fn tl_toggle(&mut self, w: &AppWindow) {
        self.tl.open = !self.tl.open;
        self.tl.record = self.tl.open;
        self.tl.playing = false;
        self.tl.time = 0.0;
        self.tl_show(w);
    }

    pub fn tl_record(&mut self, w: &AppWindow) {
        self.tl.record = !self.tl.record;
        self.push_timeline(w);
    }

    pub fn tl_play(&mut self, w: &AppWindow) {
        self.tl.playing = !self.tl.playing;
        if self.tl.playing {
            if self.tl.time >= self.duration() {
                self.tl.time = 0.0;
            }
            self.tl.from = Instant::now().checked_sub(Duration::from_secs_f32(self.tl.time));
            self.push_timeline(w);
        } else {
            self.tl_show(w);
        }
    }

    /// Nächstes Bild beim Abspielen. `false`: es läuft nicht.
    pub(super) fn tl_step(&mut self, w: &AppWindow) -> bool {
        if !self.tl.open || !self.tl.playing {
            return false;
        }
        let d = self.duration().max(0.5);
        let secs = self.tl.from.map_or(0.0, |f| f.elapsed().as_secs_f32());
        self.tl.time = secs % d;
        self.redraw(w);
        self.push_sel(w);
        w.global::<Ed>().set_tl_time(self.tl.time);
        true
    }

    pub fn tl_seek(&mut self, secs: f32, w: &AppWindow) {
        let t = snap(secs, self.duration());
        if !self.tl.playing && t == self.tl.time {
            return;
        }
        self.tl.playing = false;
        self.tl.time = t;
        self.tl_show(w);
    }

    /// Eine Änderung an den Schlüsselbildern der gewählten Ebenen, mit „Rückgängig“.
    fn edit_keys(
        &mut self,
        layers: Vec<usize>,
        w: &AppWindow,
        mut f: impl FnMut(&mut Vec<anim::Key>) -> bool,
    ) {
        let Some(p) = self.pkg() else { return };
        let before = p.theme.clone();
        let Some(p) = self.pkg_mut() else { return };
        let mut changed = false;
        for i in layers {
            if let Some(l) = p.theme.layers.get_mut(i) {
                changed |= f(&mut l.fx.keys);
            }
        }
        if !changed {
            return;
        }
        self.hist.record(&before, self.sel, None);
        self.changed(w);
        self.push_fields(w);
        self.push_timeline(w);
    }

    pub fn tl_add_key(&mut self, w: &AppWindow) {
        let t = self.tl.time;
        self.edit_keys(self.selection(), w, |keys| {
            let mut k = anim::sample(keys, t);
            k.t = t;
            anim::set(keys, k)
        });
    }

    pub fn tl_delete_key(&mut self, w: &AppWindow) {
        let t = self.tl.time;
        self.edit_keys(self.selection(), w, |keys| {
            anim::index_at(keys, t).map(|i| keys.remove(i)).is_some()
        });
    }

    pub fn tl_ease(&mut self, w: &AppWindow) {
        let t = self.tl.time;
        self.edit_keys(self.selection(), w, |keys| {
            let Some(i) = anim::index_at(keys, t) else {
                return false;
            };
            let n = Ease::ALL.iter().position(|e| *e == keys[i].ease);
            keys[i].ease = Ease::ALL[(n.unwrap_or(0) + 1) % Ease::ALL.len()];
            true
        });
    }

    /// Schlüsselbild auf der Leiste verschieben; die Zeit geht mit.
    pub fn tl_move_key(&mut self, layer: i32, from: f32, to: f32, w: &AppWindow) {
        let Ok(layer) = usize::try_from(layer) else {
            return;
        };
        let to = snap(to, self.duration());
        self.tl.time = to;
        self.edit_keys(vec![layer], w, |keys| {
            let Some(i) = anim::index_at(keys, from) else {
                return false;
            };
            let mut k = keys.remove(i);
            if let Some(j) = anim::index_at(keys, to) {
                keys.remove(j);
            }
            k.t = to;
            let at = keys.partition_point(|o| o.t < to);
            keys.insert(at, k);
            true
        });
        self.tl_show(w);
    }

    pub fn tl_duration(&mut self, value: &str, w: &AppWindow) {
        let Some(v) = value
            .trim()
            .replace(',', ".")
            .parse::<f32>()
            .ok()
            .filter(|v| (0.5..=anim::MAX_DURATION).contains(v))
        else {
            self.push_timeline(w);
            return;
        };
        let Some(p) = self.pkg() else { return };
        // Schlüsselbilder hinter dem neuen Ende bleiben erhalten.
        if p.theme.canvas.duration == v {
            return;
        }
        let before = p.theme.clone();
        self.hist.record(&before, self.sel, Some("duration"));
        if let Some(p) = self.pkg_mut() {
            p.theme.canvas.duration = v;
        }
        self.tl.time = self.tl.time.min(v);
        self.dirty = true;
        self.push_header(w);
        self.tl_show(w);
    }

    pub(super) fn push_timeline(&self, w: &AppWindow) {
        let ed = w.global::<Ed>();
        ed.set_tl_open(self.tl.open);
        ed.set_tl_record(self.tl.record);
        ed.set_tl_playing(self.tl.playing);
        ed.set_tl_time(self.tl.time);
        let d = self.duration();
        ed.set_tl_duration(d);
        let Some(p) = self.pkg().filter(|_| self.tl.open) else {
            ed.set_tl_tracks(ModelRc::default());
            ed.set_tl_ease("".into());
            return;
        };
        let selected = self.selection();
        // Oberste Ebene zuerst, wie im Explorer: alles Animierte und die Auswahl.
        let tracks: Vec<EdTrack> = p
            .theme
            .layers
            .iter()
            .enumerate()
            .rev()
            .filter(|(i, l)| !l.fx.keys.is_empty() || selected.contains(i))
            .map(|(i, l)| {
                let name = if l.fx.name.is_empty() {
                    kind_label(edit::kind_of(l))
                } else {
                    l.fx.name.clone()
                };
                let keys: Vec<f32> = l.fx.keys.iter().map(|k| k.t).collect();
                EdTrack {
                    index: i as i32,
                    name: name.into(),
                    selected: selected.contains(&i),
                    keys: ModelRc::new(VecModel::from(keys)),
                }
            })
            .collect();
        ed.set_tl_tracks(ModelRc::new(VecModel::from(tracks)));
        let ease = self
            .sel
            .and_then(|i| p.theme.layers.get(i))
            .and_then(|l| {
                let i = anim::index_at(&l.fx.keys, self.tl.time)?;
                Some(t(&format!("ed.ease.{}", l.fx.keys[i].ease.key())))
            })
            .unwrap_or_default();
        ed.set_tl_ease(ease.into());
    }
}
