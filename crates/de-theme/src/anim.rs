// SPDX-License-Identifier: GPL-3.0-or-later
//! Keyframes: a layer gets a pose at certain times, and in between it is interpolated. The values
//! are deviations from the layer's base – if you move the layer itself, the whole animation moves
//! along with it.

use serde::{Deserialize, Serialize};

use crate::model::{Layer, LayerEntry, Rect};

/// A theme does not accept more keyframes per layer.
pub const MAX_KEYS: usize = 120;
/// Longest timeline in seconds.
pub const MAX_DURATION: f32 = 120.0;
/// Two times closer than this are the same keyframe.
pub const SAME_TIME: f32 = 0.05;

/// How the motion **to** this keyframe runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    /// Ease in and brake gently.
    #[default]
    Smooth,
    /// Uniform.
    Linear,
    /// Jump: everything stays still until the time.
    Hold,
    /// Slightly overshoots the target and comes back.
    Back,
}

impl Ease {
    pub const ALL: [Ease; 4] = [Ease::Smooth, Ease::Linear, Ease::Hold, Ease::Back];

    pub fn key(self) -> &'static str {
        match self {
            Ease::Smooth => "smooth",
            Ease::Linear => "linear",
            Ease::Hold => "hold",
            Ease::Back => "back",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.key() == k)
    }

    fn apply(self, f: f32) -> f32 {
        match self {
            Ease::Smooth => f * f * (3.0 - 2.0 * f),
            Ease::Linear => f,
            Ease::Hold => {
                if f >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Ease::Back => {
                let g = f - 1.0;
                1.0 + 2.7 * g * g * g + 1.7 * g * g
            }
        }
    }
}

fn zero(v: &f32) -> bool {
    *v == 0.0
}
fn one(v: &f32) -> bool {
    *v == 1.0
}
fn smooth(e: &Ease) -> bool {
    *e == Ease::Smooth
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Key {
    /// Seconds from the start of the timeline.
    pub t: f32,
    /// Offset in fractions of the canvas.
    #[serde(skip_serializing_if = "zero")]
    pub x: f32,
    #[serde(skip_serializing_if = "zero")]
    pub y: f32,
    /// Size as a multiple, around the centre.
    #[serde(skip_serializing_if = "one")]
    pub sx: f32,
    #[serde(skip_serializing_if = "one")]
    pub sy: f32,
    /// Additional rotation in degrees.
    #[serde(skip_serializing_if = "zero")]
    pub rotate: f32,
    /// Opacity as a multiple.
    #[serde(skip_serializing_if = "one")]
    pub opacity: f32,
    /// 3D objects only: additional tilt and rotation in degrees.
    #[serde(skip_serializing_if = "zero")]
    pub rx: f32,
    #[serde(skip_serializing_if = "zero")]
    pub ry: f32,
    #[serde(skip_serializing_if = "smooth")]
    pub ease: Ease,
}

impl Default for Key {
    fn default() -> Self {
        Key {
            t: 0.0,
            x: 0.0,
            y: 0.0,
            sx: 1.0,
            sy: 1.0,
            rotate: 0.0,
            opacity: 1.0,
            rx: 0.0,
            ry: 0.0,
            ease: Ease::Smooth,
        }
    }
}

/// Pose at time `t`. Before the first and after the last keyframe everything stays still.
/// `keys` must be sorted by time.
pub fn sample(keys: &[Key], t: f32) -> Key {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return Key::default();
    };
    if t <= first.t {
        return Key { t, ..*first };
    }
    if t >= last.t {
        return Key { t, ..*last };
    }
    let n = keys.partition_point(|k| k.t <= t);
    let (a, b) = (keys[n - 1], keys[n]);
    let f = b.ease.apply((t - a.t) / (b.t - a.t).max(1e-4));
    let mix = |a: f32, b: f32| a + (b - a) * f;
    Key {
        t,
        x: mix(a.x, b.x),
        y: mix(a.y, b.y),
        sx: mix(a.sx, b.sx),
        sy: mix(a.sy, b.sy),
        rotate: mix(a.rotate, b.rotate),
        opacity: mix(a.opacity, b.opacity).clamp(0.0, 1.0),
        rx: mix(a.rx, b.rx),
        ry: mix(a.ry, b.ry),
        ease: b.ease,
    }
}

/// Keyframe at `t`, if one lies (almost) exactly there.
pub fn index_at(keys: &[Key], t: f32) -> Option<usize> {
    keys.iter().position(|k| (k.t - t).abs() < SAME_TIME)
}

/// Sets a keyframe (replaces one at the same time). `false`: the layer is full.
pub fn set(keys: &mut Vec<Key>, mut key: Key) -> bool {
    if let Some(i) = index_at(keys, key.t) {
        key.t = keys[i].t;
        key.ease = keys[i].ease;
        keys[i] = key;
        return true;
    }
    if keys.len() >= MAX_KEYS {
        return false;
    }
    let at = keys.partition_point(|k| k.t < key.t);
    keys.insert(at, key);
    true
}

fn scaled(r: Rect, sx: f32, sy: f32) -> Rect {
    Rect {
        x: r.x + r.w * (1.0 - sx) / 2.0,
        y: r.y + r.h * (1.0 - sy) / 2.0,
        w: r.w * sx,
        h: r.h * sy,
    }
}

/// The layer the way it looks at time `t`: pose, size, rotation and opacity live in the layer
/// itself, without keyframes. The editor then works with it like with any other.
pub fn pose(e: &LayerEntry, t: f32) -> LayerEntry {
    let mut out = e.clone();
    if e.fx.keys.is_empty() {
        return out;
    }
    let k = sample(&e.fx.keys, t);
    out.fx.keys.clear();
    let r = crate::edit::rect_of(e);
    let mut r = scaled(r, k.sx, k.sy);
    r.x += k.x;
    r.y += k.y;
    *crate::edit::rect_mut(&mut out) = r;
    out.fx.rotate = e.fx.rotate + k.rotate;
    out.fx.opacity = e.fx.opacity * k.opacity;
    if let Layer::Model { rx, ry, .. } = &mut out.layer {
        *rx += k.rx;
        *ry += k.ry;
    }
    out
}

/// Takes back into the keyframed layer a change that was made to the layer shown at time
/// `t` (`before` → `after`, both from [`pose`]).
///
/// With `record` this becomes a keyframe at `t`. Without `record` the base changes, and the
/// animation moves along with it. Everything that is not pose, size, rotation or opacity (colour,
/// text …) always applies to the whole layer.
pub fn merge(
    base: &LayerEntry,
    before: &LayerEntry,
    after: &LayerEntry,
    t: f32,
    record: bool,
) -> LayerEntry {
    let (b, a) = (crate::edit::rect_of(before), crate::edit::rect_of(after));
    let mut out = after.clone();
    out.fx.keys = base.fx.keys.clone();
    let angles = |e: &LayerEntry| match e.layer {
        Layer::Model { rx, ry, .. } => (rx, ry),
        _ => (0.0, 0.0),
    };
    let ((brx, bry), (arx, ary)) = (angles(before), angles(after));
    let dop = after.fx.opacity - before.fx.opacity;
    let drot = after.fx.rotate - before.fx.rotate;
    // Restore the base.
    let base_rect = crate::edit::rect_of(base);
    let restore = |out: &mut LayerEntry| {
        *crate::edit::rect_mut(out) = base_rect;
        out.fx.rotate = base.fx.rotate;
        out.fx.opacity = base.fx.opacity;
        if let (Layer::Model { rx, ry, .. }, (ox, oy)) = (&mut out.layer, angles(base)) {
            (*rx, *ry) = (ox, oy);
        }
    };
    let same = |x: f32, y: f32| (x - y).abs() < 1e-5;
    let moved = !(same(a.x, b.x) && same(a.y, b.y) && same(a.w, b.w) && same(a.h, b.h));
    let changed = moved || drot != 0.0 || dop != 0.0 || arx != brx || ary != bry;
    if !changed {
        restore(&mut out);
        return out;
    }
    // At the very beginning of a layer that has not moved yet there is nothing to take back.
    if record && !(base.fx.keys.is_empty() && t < SAME_TIME) {
        restore(&mut out);
        let mut k = sample(&base.fx.keys, t);
        k.t = t.max(0.0);
        k.sx *= a.w / b.w.max(1e-5);
        k.sy *= a.h / b.h.max(1e-5);
        // Offset of the centre.
        k.x += (a.x + a.w / 2.0) - (b.x + b.w / 2.0);
        k.y += (a.y + a.h / 2.0) - (b.y + b.h / 2.0);
        k.rotate += drot;
        if dop != 0.0 {
            k.opacity = (after.fx.opacity / base.fx.opacity.max(0.01)).clamp(0.0, 1.0);
        }
        k.rx += arx - brx;
        k.ry += ary - bry;
        // The first keyframe after the start: before it the layer stood on its base, otherwise
        // there would be no motion at all.
        if out.fx.keys.is_empty() && k.t >= SAME_TIME {
            out.fx.keys.push(Key::default());
        }
        set(&mut out.fx.keys, k);
    } else {
        let (sx, sy) = (a.w / b.w.max(1e-5), a.h / b.h.max(1e-5));
        let mut r = base_rect;
        r.w *= sx;
        r.h *= sy;
        r.x = base_rect.x + base_rect.w / 2.0 + (a.x + a.w / 2.0) - (b.x + b.w / 2.0) - r.w / 2.0;
        r.y = base_rect.y + base_rect.h / 2.0 + (a.y + a.h / 2.0) - (b.y + b.h / 2.0) - r.h / 2.0;
        *crate::edit::rect_mut(&mut out) = r;
        out.fx.rotate = base.fx.rotate + drot;
        out.fx.opacity = (base.fx.opacity + dop).clamp(0.0, 1.0);
        if let (Layer::Model { rx, ry, .. }, (ox, oy)) = (&mut out.layer, angles(base)) {
            (*rx, *ry) = (ox + arx - brx, oy + ary - bry);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_layer() -> LayerEntry {
        LayerEntry::from(Layer::Rect {
            rect: Rect {
                x: 0.1,
                y: 0.2,
                w: 0.2,
                h: 0.4,
            },
            color: "#ffffff".into(),
            radius: 0.0,
        })
    }

    #[test]
    fn samples_between_keys_and_holds_outside() {
        let keys = [
            Key {
                t: 1.0,
                ..Key::default()
            },
            Key {
                t: 3.0,
                x: 0.5,
                ease: Ease::Linear,
                ..Key::default()
            },
        ];
        assert_eq!(sample(&keys, 0.0).x, 0.0);
        assert_eq!(sample(&keys, 2.0).x, 0.25);
        assert_eq!(sample(&keys, 9.0).x, 0.5);
        assert_eq!(sample(&[], 1.0), Key::default());
    }

    #[test]
    fn recording_a_move_creates_start_and_end() {
        let base = rect_layer();
        let before = pose(&base, 2.0);
        let mut after = before.clone();
        crate::edit::rect_mut(&mut after).x += 0.3;
        let out = merge(&base, &before, &after, 2.0, true);
        assert_eq!(crate::edit::rect_of(&out), crate::edit::rect_of(&base));
        assert_eq!(out.fx.keys.len(), 2);
        assert!((sample(&out.fx.keys, 2.0).x - 0.3).abs() < 1e-5);
        assert_eq!(sample(&out.fx.keys, 0.0).x, 0.0);
        let shown = crate::edit::rect_of(&pose(&out, 2.0));
        assert!((shown.x - 0.4).abs() < 1e-5);
    }

    #[test]
    fn without_recording_the_whole_animation_moves() {
        let mut base = rect_layer();
        base.fx.keys = vec![
            Key::default(),
            Key {
                t: 2.0,
                x: 0.3,
                sx: 2.0,
                ..Key::default()
            },
        ];
        let before = pose(&base, 2.0);
        let mut after = before.clone();
        crate::edit::rect_mut(&mut after).y += 0.1;
        let out = merge(&base, &before, &after, 2.0, false);
        assert_eq!(out.fx.keys, base.fx.keys);
        let r = crate::edit::rect_of(&out);
        assert!((r.y - 0.3).abs() < 1e-5 && (r.x - 0.1).abs() < 1e-5);
    }

    #[test]
    fn untouched_layer_stays_exactly_the_same() {
        let mut base = rect_layer();
        base.fx.keys = vec![Key {
            t: 1.0,
            x: 0.123,
            ..Key::default()
        }];
        let p = pose(&base, 1.0);
        assert_eq!(merge(&base, &p, &p, 1.0, true), base);
    }
}
