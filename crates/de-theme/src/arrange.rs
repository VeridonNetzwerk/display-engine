// SPDX-License-Identifier: GPL-3.0-or-later
//! Anordnen im Editor: Griffe, Einrasten, Ausrichten und Arbeiten mit mehreren Ebenen.

use crate::edit::{rect_mut, rect_of};
use crate::model::{Canvas, LayerEntry, Rect, Theme};
use crate::package::MAX_LAYERS;

/// Kleinste Kantenlänge einer Ebene in Pixeln.
pub const MIN_PX: f32 = 4.0;

/// Zieht die Kanten, an denen der Griff sitzt. `hx`/`hy`: -1 links bzw. oben, 0 keine,
/// 1 rechts bzw. unten. `keep_aspect` hält bei Eckgriffen das Seitenverhältnis.
pub fn resize_handle(
    base: Rect,
    (hx, hy): (i32, i32),
    dx: f32,
    dy: f32,
    canvas: &Canvas,
    keep_aspect: bool,
) -> Rect {
    let min_w = MIN_PX / canvas.width.max(1) as f32;
    let min_h = MIN_PX / canvas.height.max(1) as f32;
    let mut w = (base.w + dx * hx as f32).max(min_w);
    let mut h = (base.h + dy * hy as f32).max(min_h);
    if keep_aspect && hx != 0 && hy != 0 && base.w > 0.0 && base.h > 0.0 {
        let k = (w / base.w).max(h / base.h);
        (w, h) = (base.w * k, base.h * k);
    }
    Rect {
        x: if hx < 0 { base.x + base.w - w } else { base.x },
        y: if hy < 0 { base.y + base.h - h } else { base.y },
        w,
        h,
    }
}

/// Kleinster Kasten um alle Rechtecke.
pub fn bounds(rects: &[Rect]) -> Option<Rect> {
    let first = *rects.first()?;
    let (mut x0, mut y0) = (first.x, first.y);
    let (mut x1, mut y1) = (first.x + first.w, first.y + first.h);
    for r in rects {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.x + r.w);
        y1 = y1.max(r.y + r.h);
    }
    Some(Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Ergebnis des Einrastens: Verschiebung und die Hilfslinien (Leinwandanteile).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Snap {
    pub dx: f32,
    pub dy: f32,
    pub guide_x: Option<f32>,
    pub guide_y: Option<f32>,
}

/// Sucht je Achse die nächste Linie (Leinwandrand, -mitte, Kanten und Mitten der anderen
/// Ebenen). `edges_x`/`edges_y` sind die Linien des bewegten Kastens, die einrasten dürfen.
pub fn snap_lines(
    edges_x: &[f32],
    edges_y: &[f32],
    others: &[Rect],
    canvas: &Canvas,
    tolerance_px: f32,
) -> Snap {
    let best = |edges: &[f32], targets: &[f32], extent: f32| -> Option<(f32, f32)> {
        let mut found: Option<(f32, f32)> = None;
        for e in edges {
            for t in targets {
                let d = t - e;
                if (d * extent).abs() <= tolerance_px
                    && found.is_none_or(|(b, _)| d.abs() < b.abs())
                {
                    found = Some((d, *t));
                }
            }
        }
        found
    };
    let mut tx = vec![0.0, 0.5, 1.0];
    let mut ty = vec![0.0, 0.5, 1.0];
    for r in others {
        tx.extend([r.x, r.x + r.w / 2.0, r.x + r.w]);
        ty.extend([r.y, r.y + r.h / 2.0, r.y + r.h]);
    }
    let x = best(edges_x, &tx, canvas.width as f32);
    let y = best(edges_y, &ty, canvas.height as f32);
    Snap {
        dx: x.map_or(0.0, |v| v.0),
        dy: y.map_or(0.0, |v| v.0),
        guide_x: x.map(|v| v.1),
        guide_y: y.map(|v| v.1),
    }
}

/// Ausrichten: `left`, `center`, `right`, `top`, `middle`, `bottom`. Eine Ebene allein richtet
/// sich an der Leinwand aus, mehrere an ihrem gemeinsamen Kasten.
pub fn align(theme: &mut Theme, sel: &[usize], mode: &str) {
    let rects: Vec<Rect> = sel
        .iter()
        .filter_map(|&i| theme.layers.get(i).map(|l| rect_of(l)))
        .collect();
    let frame = match rects.len() {
        0 => return,
        1 => Rect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        },
        _ => bounds(&rects).expect("nicht leer"),
    };
    for &i in sel {
        let Some(l) = theme.layers.get_mut(i) else {
            continue;
        };
        let r = rect_mut(l);
        match mode {
            "left" => r.x = frame.x,
            "center" => r.x = frame.x + (frame.w - r.w) / 2.0,
            "right" => r.x = frame.x + frame.w - r.w,
            "top" => r.y = frame.y,
            "middle" => r.y = frame.y + (frame.h - r.h) / 2.0,
            "bottom" => r.y = frame.y + frame.h - r.h,
            _ => return,
        }
    }
}

/// Gleiche Abstände zwischen mindestens drei Ebenen (`horizontal` oder senkrecht).
pub fn distribute(theme: &mut Theme, sel: &[usize], horizontal: bool) {
    let mut v: Vec<(usize, Rect)> = sel
        .iter()
        .filter_map(|&i| theme.layers.get(i).map(|l| (i, rect_of(l))))
        .collect();
    if v.len() < 3 {
        return;
    }
    let start = |r: &Rect| if horizontal { r.x } else { r.y };
    let size = |r: &Rect| if horizontal { r.w } else { r.h };
    v.sort_by(|a, b| start(&a.1).total_cmp(&start(&b.1)));
    let lo = start(&v[0].1);
    let hi = v
        .iter()
        .map(|(_, r)| start(r) + size(r))
        .fold(f32::MIN, f32::max);
    let used: f32 = v.iter().map(|(_, r)| size(r)).sum();
    let gap = (hi - lo - used) / (v.len() - 1) as f32;
    let mut at = lo;
    for (i, r) in v {
        let t = rect_mut(&mut theme.layers[i]);
        if horizontal {
            t.x = at;
        } else {
            t.y = at;
        }
        at += size(&r) + gap;
    }
}

/// Entfernt die gewählten Ebenen.
pub fn remove(theme: &mut Theme, sel: &[usize]) {
    let mut i = 0;
    theme.layers.retain(|_| {
        let keep = !sel.contains(&i);
        i += 1;
        keep
    });
}

/// Kopien der gewählten Ebenen in Zeichenreihenfolge (für die Zwischenablage).
pub fn copy(theme: &Theme, sel: &[usize]) -> Vec<LayerEntry> {
    let mut sel = sel.to_vec();
    sel.sort_unstable();
    sel.iter()
        .filter_map(|&i| theme.layers.get(i).cloned())
        .collect()
}

/// Fügt Ebenen über `above` (sonst ganz oben) ein, um `offset_px` versetzt. Gibt die neuen
/// Stellen zurück; was nicht mehr passt, bleibt weg.
pub fn paste(
    theme: &mut Theme,
    layers: &[LayerEntry],
    above: Option<usize>,
    offset_px: f32,
) -> Vec<usize> {
    let (cw, ch) = (theme.canvas.width as f32, theme.canvas.height as f32);
    let start = above.map_or(theme.layers.len(), |i| (i + 1).min(theme.layers.len()));
    let room = MAX_LAYERS.saturating_sub(theme.layers.len());
    let mut out = Vec::new();
    for (at, l) in (start..).zip(layers.iter().take(room)) {
        let mut l = l.clone();
        let r = rect_mut(&mut l);
        r.x += offset_px / cw;
        r.y += offset_px / ch;
        theme.layers.insert(at, l);
        out.push(at);
    }
    out
}

/// Verschiebt Ebene `from` an die Stelle `to` (Ziehen im Explorer).
pub fn move_to(theme: &mut Theme, from: usize, to: usize) -> Option<usize> {
    if from >= theme.layers.len() {
        return None;
    }
    let l = theme.layers.remove(from);
    let to = to.min(theme.layers.len());
    theme.layers.insert(to, l);
    Some(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{blank, new_layer};

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn theme(rects: &[Rect]) -> Theme {
        let mut t = blank(1000, 500, "t");
        for want in rects {
            let mut l: LayerEntry = new_layer("rect", &t.canvas).unwrap().into();
            *rect_mut(&mut l) = *want;
            t.layers.push(l);
        }
        t
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn left_top_handle_keeps_the_opposite_corner() {
        let c = theme(&[]).canvas;
        let n = resize_handle(r(0.2, 0.2, 0.4, 0.4), (-1, -1), 0.1, 0.2, &c, false);
        assert!(close(n.x, 0.3) && close(n.w, 0.3) && close(n.y, 0.4) && close(n.h, 0.2));
        let n = resize_handle(r(0.2, 0.2, 0.4, 0.4), (1, 0), 0.1, 0.3, &c, true);
        assert!(close(n.w, 0.5) && close(n.h, 0.4));
        let n = resize_handle(r(0.2, 0.2, 0.4, 0.4), (1, 1), 0.4, 0.0, &c, true);
        assert!(close(n.w, 0.8) && close(n.h, 0.8));
    }

    #[test]
    fn snaps_to_canvas_and_neighbours() {
        let c = theme(&[]).canvas;
        let s = snap_lines(&[0.497], &[0.303], &[r(0.1, 0.3, 0.2, 0.2)], &c, 6.0);
        assert!(close(s.dx, 0.003) && s.guide_x == Some(0.5));
        assert!(close(s.dy, -0.003) && s.guide_y == Some(0.3));
        assert_eq!(snap_lines(&[0.4], &[0.4], &[], &c, 6.0), Snap::default());
    }

    #[test]
    fn align_and_distribute() {
        let mut t = theme(&[r(0.3, 0.3, 0.1, 0.1)]);
        align(&mut t, &[0], "right");
        assert!(close(rect_of(&t.layers[0]).x, 0.9));
        let mut t = theme(&[
            r(0.0, 0.1, 0.1, 0.1),
            r(0.2, 0.3, 0.1, 0.1),
            r(0.8, 0.5, 0.2, 0.1),
        ]);
        distribute(&mut t, &[0, 1, 2], true);
        assert!(close(rect_of(&t.layers[1]).x, 0.4));
        align(&mut t, &[0, 1, 2], "top");
        assert!(t.layers.iter().all(|l| close(rect_of(l).y, 0.1)));
    }

    #[test]
    fn copy_paste_remove_and_move() {
        let mut t = theme(&[r(0.0, 0.0, 0.1, 0.1), r(0.5, 0.5, 0.1, 0.1)]);
        let clip = copy(&t, &[1, 0]);
        assert_eq!(paste(&mut t, &clip, None, 10.0), vec![2, 3]);
        assert!(close(rect_of(&t.layers[2]).x, 0.01));
        remove(&mut t, &[0, 2]);
        assert_eq!(t.layers.len(), 2);
        assert_eq!(move_to(&mut t, 0, 9), Some(1));
    }
}
