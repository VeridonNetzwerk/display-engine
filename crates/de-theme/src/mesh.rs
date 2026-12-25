// SPDX-License-Identifier: GPL-3.0-or-later
//! 3D-Objekte: fertige Formen oder eigene OBJ-/STL-Dateien, in Software zu einem flachen Bild
//! gezeichnet (Tiefenpuffer, Licht von links oben, geglättete Kanten).

use std::collections::HashMap;

/// Mehr Dreiecke würden das Zeichnen ausbremsen.
pub const MAX_TRIANGLES: usize = 60_000;
pub const EXTENSIONS: [&str; 2] = ["obj", "stl"];
/// Vorsilbe für die eingebauten Formen in `Layer::Model::src`.
pub const BUILTIN: &str = "builtin:";
pub const SHAPES: [&str; 6] = ["cube", "sphere", "torus", "crystal", "cylinder", "cone"];

pub fn is_model_name(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

type V = [f32; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Dreiecke mit Normale je Ecke, in eine Kugel mit Radius 1 um den Ursprung eingepasst.
/// y zeigt nach oben, z zum Betrachter.
#[derive(Debug, Clone)]
pub struct Mesh {
    tris: Vec<([V; 3], [V; 3])>,
}

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.tris.len()
    }

    /// Aus Eckpunkten und Dreiecken. Kanten bis 45° werden weich gezeichnet.
    fn build(mut verts: Vec<V>, faces: Vec<[usize; 3]>) -> Option<Mesh> {
        if faces.is_empty() || verts.iter().any(|v| v.iter().any(|c| !c.is_finite())) {
            return None;
        }
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for f in &faces {
            for &i in f {
                for a in 0..3 {
                    lo[a] = lo[a].min(verts[i][a]);
                    hi[a] = hi[a].max(verts[i][a]);
                }
            }
        }
        let mid = [
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ];
        let radius = faces
            .iter()
            .flatten()
            .map(|&i| {
                let d = sub(verts[i], mid);
                dot(d, d).sqrt()
            })
            .fold(0.0f32, f32::max);
        if !(radius > 0.0 && radius.is_finite()) {
            return None;
        }
        for v in &mut verts {
            let d = sub(*v, mid);
            *v = [d[0] / radius, d[1] / radius, d[2] / radius];
        }
        // Gleiche Orte zusammenfassen (STL wiederholt jede Ecke je Dreieck).
        let place = |v: V| v.map(|c| (c * 20_000.0).round() as i32);
        let flat: Vec<V> = faces
            .iter()
            .map(|f| cross(sub(verts[f[1]], verts[f[0]]), sub(verts[f[2]], verts[f[0]])))
            .collect();
        let mut around: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
        for (n, f) in faces.iter().enumerate() {
            for &i in f {
                around.entry(place(verts[i])).or_default().push(n);
            }
        }
        let tris = faces
            .iter()
            .enumerate()
            .map(|(n, f)| {
                let own = unit(flat[n]);
                let normals = f.map(|i| {
                    let mut sum = [0.0; 3];
                    for &m in around[&place(verts[i])].iter().take(64) {
                        if dot(unit(flat[m]), own) > 0.7 {
                            sum = add(sum, flat[m]);
                        }
                    }
                    if dot(sum, sum) > 0.0 { unit(sum) } else { own }
                });
                (f.map(|i| verts[i]), normals)
            })
            .collect();
        Some(Mesh { tris })
    }
}

/// Liest eine Modelldatei. `name` entscheidet nach der Endung.
pub fn load(name: &str, bytes: &[u8]) -> Result<Mesh, String> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".stl") {
        parse_stl(bytes)
    } else if lower.ends_with(".obj") {
        parse_obj(bytes)
    } else {
        Err("3D-Objekte: nur OBJ und STL".into())
    }
}

fn too_big() -> String {
    format!("3D-Objekt hat mehr als {MAX_TRIANGLES} Dreiecke")
}

fn unreadable() -> String {
    "3D-Datei ist leer oder unlesbar".into()
}

fn parse_obj(bytes: &[u8]) -> Result<Mesh, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut verts: Vec<V> = Vec::new();
    let mut faces: Vec<[usize; 3]> = Vec::new();
    for line in text.lines() {
        let mut p = line.split_whitespace();
        match p.next() {
            Some("v") => {
                let mut c = [0.0; 3];
                for v in &mut c {
                    *v = p
                        .next()
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(unreadable)?;
                }
                if verts.len() >= MAX_TRIANGLES * 3 {
                    return Err(too_big());
                }
                verts.push(c);
            }
            Some("f") => {
                let mut corners = Vec::new();
                for part in p.take(64) {
                    let n: i64 = part
                        .split('/')
                        .next()
                        .and_then(|s| s.parse().ok())
                        .ok_or_else(unreadable)?;
                    let i = if n < 0 { verts.len() as i64 + n } else { n - 1 };
                    if i < 0 || i as usize >= verts.len() {
                        return Err(unreadable());
                    }
                    corners.push(i as usize);
                }
                // Vielecke als Fächer.
                for w in 1..corners.len().saturating_sub(1) {
                    faces.push([corners[0], corners[w], corners[w + 1]]);
                }
                if faces.len() > MAX_TRIANGLES {
                    return Err(too_big());
                }
            }
            _ => {}
        }
    }
    Mesh::build(verts, faces).ok_or_else(unreadable)
}

fn parse_stl(bytes: &[u8]) -> Result<Mesh, String> {
    let mut verts: Vec<V> = Vec::new();
    // Binär: 80 Bytes Kopf, Anzahl, je Dreieck 50 Bytes.
    let count = bytes
        .get(80..84)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if let Some(n) = count
        && n.checked_mul(50).and_then(|v| v.checked_add(84)) == Some(bytes.len())
    {
        if n > MAX_TRIANGLES {
            return Err(too_big());
        }
        for tri in bytes[84..].as_chunks::<50>().0 {
            for c in tri[12..48].as_chunks::<12>().0 {
                let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
                verts.push([f(0), f(4), f(8)]);
            }
        }
    } else {
        let text = String::from_utf8_lossy(bytes);
        let mut words = text.split_whitespace();
        while let Some(w) = words.next() {
            if w != "vertex" {
                continue;
            }
            let mut c = [0.0; 3];
            for v in &mut c {
                *v = words
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(unreadable)?;
            }
            if verts.len() >= MAX_TRIANGLES * 3 {
                return Err(too_big());
            }
            verts.push(c);
        }
    }
    // STL zeigt üblicherweise mit z nach oben.
    for v in &mut verts {
        *v = [v[0], v[2], -v[1]];
    }
    let faces = (0..verts.len() / 3)
        .map(|i| [i * 3, i * 3 + 1, i * 3 + 2])
        .collect();
    Mesh::build(verts, faces).ok_or_else(unreadable)
}

/// Eine der fertigen Formen aus [`SHAPES`].
pub fn builtin(shape: &str) -> Option<Mesh> {
    use std::f32::consts::TAU;
    let mut v: Vec<V> = Vec::new();
    let mut f: Vec<[usize; 3]> = Vec::new();
    // Gitter aus `rows`×`cols` Feldern über eine Fläche (u, v in 0–1).
    let mut grid = |cols: usize, rows: usize, at: &dyn Fn(f32, f32) -> V| {
        let start = v.len();
        for r in 0..=rows {
            for c in 0..=cols {
                v.push(at(c as f32 / cols as f32, r as f32 / rows as f32));
            }
        }
        for r in 0..rows {
            for c in 0..cols {
                let a = start + r * (cols + 1) + c;
                let b = a + cols + 1;
                f.push([a, b, a + 1]);
                f.push([a + 1, b, b + 1]);
            }
        }
    };
    let ring = |u: f32, radius: f32, y: f32| {
        let a = u * TAU;
        [radius * a.sin(), y, radius * a.cos()]
    };
    match shape {
        "cube" => {
            // sechs Seiten: Normale, rechts, oben
            for (n, r, u) in [
                ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
                ([0., 0., -1.], [-1., 0., 0.], [0., 1., 0.]),
                ([1., 0., 0.], [0., 0., -1.], [0., 1., 0.]),
                ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
                ([0., 1., 0.], [1., 0., 0.], [0., 0., -1.]),
                ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
            ] {
                let (n, r, u): (V, V, V) = (n, r, u);
                grid(1, 1, &|s, t| {
                    let (s, t) = (s * 2.0 - 1.0, 1.0 - t * 2.0);
                    [0, 1, 2].map(|a| n[a] + r[a] * s + u[a] * t)
                });
            }
        }
        "sphere" => grid(48, 24, &|u, t| {
            let b = t * TAU / 2.0;
            ring(u, b.sin(), b.cos())
        }),
        "torus" => grid(48, 20, &|u, t| {
            let b = -t * TAU;
            ring(u, 1.0 + 0.4 * b.cos(), 0.4 * b.sin())
        }),
        "crystal" => grid(6, 2, &|u, t| match (t * 2.0).round() as i32 {
            0 => [0.0, 1.5, 0.0],
            1 => ring(u, 0.85, 0.0),
            _ => [0.0, -1.5, 0.0],
        }),
        "cylinder" => grid(48, 3, &|u, t| match (t * 3.0).round() as i32 {
            0 => [0.0, 1.0, 0.0],
            1 => ring(u, 0.8, 1.0),
            2 => ring(u, 0.8, -1.0),
            _ => [0.0, -1.0, 0.0],
        }),
        "cone" => grid(48, 2, &|u, t| match (t * 2.0).round() as i32 {
            0 => [0.0, 1.2, 0.0],
            1 => ring(u, 1.0, -0.8),
            _ => [0.0, -0.8, 0.0],
        }),
        _ => return None,
    }
    // Entartete Dreiecke an den Polen stören nicht (Fläche 0 wird beim Zeichnen übersprungen).
    Mesh::build(v, f)
}

/// Wie das Objekt gedreht ist, in Grad.
#[derive(Debug, Clone, Copy, Default)]
pub struct View {
    pub rx: f32,
    pub ry: f32,
    pub rz: f32,
}

fn rotate(v: V, view: (f32, f32, f32, f32, f32, f32)) -> V {
    let (sx, cx, sy, cy, sz, cz) = view;
    // erst um die eigene Achse (y), dann neigen (x), dann in der Bildebene (z)
    let v = [v[0] * cy + v[2] * sy, v[1], -v[0] * sy + v[2] * cy];
    let v = [v[0], v[1] * cx - v[2] * sx, v[1] * sx + v[2] * cx];
    [v[0] * cz + v[1] * sz, -v[0] * sz + v[1] * cz, v[2]]
}

/// Zeichnet das Objekt in ein `w`×`h` großes Bild (vormultipliziertes RGBA). `color` hat eine
/// gerade Deckkraft. `wire`: nur Kanten.
pub fn render(mesh: &Mesh, w: u32, h: u32, view: View, color: [u8; 4], wire: bool) -> Vec<u8> {
    const SS: usize = 2;
    let (w, h) = (w as usize, h as usize);
    let (sw, sh) = (w * SS, h * SS);
    // Treffer je Unterpunkt: Tiefe und Helligkeit.
    let mut depth = vec![f32::MIN; sw * sh];
    let mut lit: Vec<[u8; 3]> = vec![[0; 3]; sw * sh];
    let trig = |d: f32| d.to_radians().sin_cos();
    let ((sx, cx), (sy, cy), (sz, cz)) = (trig(view.rx), trig(view.ry), trig(view.rz));
    let rot = (sx, cx, sy, cy, sz, cz);
    let light = unit([-0.45, 0.6, 0.65]);
    let half = unit(add(light, [0.0, 0.0, 1.0]));
    // Leichte Fluchtpunkt-Verkürzung.
    const EYE: f32 = 4.5;
    let fit = (sw.min(sh) as f32) / 2.0 * ((EYE * EYE - 1.0).sqrt() / EYE);
    let project = |p: V| {
        let s = EYE / (EYE - p[2]);
        (
            sw as f32 / 2.0 + p[0] * s * fit,
            sh as f32 / 2.0 - p[1] * s * fit,
        )
    };
    for (pos, normals) in &mesh.tris {
        let p = pos.map(|v| rotate(v, rot));
        let n = normals.map(|v| rotate(v, rot));
        let s = p.map(project);
        let area = (s[1].0 - s[0].0) * (s[2].1 - s[0].1) - (s[2].0 - s[0].0) * (s[1].1 - s[0].1);
        if area.abs() < 1e-4 {
            continue;
        }
        let x0 = s
            .iter()
            .map(|q| q.0)
            .fold(f32::MAX, f32::min)
            .floor()
            .max(0.0) as usize;
        let y0 = s
            .iter()
            .map(|q| q.1)
            .fold(f32::MAX, f32::min)
            .floor()
            .max(0.0) as usize;
        let x1 = (s
            .iter()
            .map(|q| q.0)
            .fold(f32::MIN, f32::max)
            .ceil()
            .max(0.0) as usize)
            .min(sw);
        let y1 = (s
            .iter()
            .map(|q| q.1)
            .fold(f32::MIN, f32::max)
            .ceil()
            .max(0.0) as usize)
            .min(sh);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let edge = |a: (f32, f32), b: (f32, f32)| {
                    ((b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0)) / area
                };
                let bary = [edge(s[1], s[2]), edge(s[2], s[0]), edge(s[0], s[1])];
                if bary.iter().any(|&b| b < -1e-5) {
                    continue;
                }
                let z = bary[0] * p[0][2] + bary[1] * p[1][2] + bary[2] * p[2][2];
                let at = y * sw + x;
                if z <= depth[at] {
                    continue;
                }
                depth[at] = z;
                // Kantennetz: nur der schmale Rand eines Dreiecks zählt, das Innere verdeckt
                // trotzdem, was dahinter liegt.
                if wire {
                    let len = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
                    let sides = [len(s[1], s[2]), len(s[2], s[0]), len(s[0], s[1])];
                    let near = (0..3).any(|i| bary[i] * area.abs() / sides[i].max(1e-3) < 1.4);
                    lit[at] = if near {
                        [color[0], color[1], color[2]]
                    } else {
                        [0; 3]
                    };
                    continue;
                }
                let mut normal = unit(
                    [0, 1, 2].map(|a| bary[0] * n[0][a] + bary[1] * n[1][a] + bary[2] * n[2][a]),
                );
                // Offene Modelle zeigen auch ihre Innenseite.
                if normal[2] < 0.0 {
                    normal = normal.map(|c| -c);
                }
                let diffuse = 0.28 + 0.72 * dot(normal, light).max(0.0);
                let gloss = dot(normal, half).max(0.0).powi(32) * 90.0;
                lit[at] = [0, 1, 2].map(|c| (color[c] as f32 * diffuse + gloss).min(255.0) as u8);
            }
        }
    }
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            let mut hits = 0u32;
            for dy in 0..SS {
                for dx in 0..SS {
                    let at = (y * SS + dy) * sw + x * SS + dx;
                    if depth[at] > f32::MIN && !(wire && lit[at] == [0; 3]) {
                        hits += 1;
                        for c in 0..3 {
                            sum[c] += lit[at][c] as u32;
                        }
                    }
                }
            }
            if hits == 0 {
                continue;
            }
            let a = color[3] as u32 * hits / (SS * SS) as u32;
            let o = (y * w + x) * 4;
            for c in 0..3 {
                out[o + c] = (sum[c] / hits * a / 255) as u8;
            }
            out[o + 3] = a as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(img: &[u8]) -> usize {
        img.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count()
    }

    #[test]
    fn every_shape_draws_something() {
        for shape in SHAPES {
            let m = builtin(shape).expect(shape);
            let view = View {
                rx: 20.0,
                ry: 30.0,
                rz: 0.0,
            };
            let img = render(&m, 100, 100, view, [200, 100, 50, 255], false);
            let n = covered(&img);
            assert!((800..9000).contains(&n), "{shape}: {n}");
            let wire = render(&m, 100, 100, view, [200, 100, 50, 255], true);
            assert!(covered(&wire) > 0 && covered(&wire) <= n, "{shape} Netz");
        }
        assert!(builtin("teapot").is_none());
    }

    #[test]
    fn reads_obj_with_polygons_and_negative_indices() {
        let obj = b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1/1 2/2 3/3 4/4\nf -4 -3 -2\n";
        assert_eq!(load("a.obj", obj).expect("obj").triangles(), 3);
        assert!(load("a.obj", b"f 1 2 3").is_err());
        assert!(load("a.obj", b"").is_err());
        assert!(load("a.gltf", obj).is_err());
    }

    #[test]
    fn reads_text_and_binary_stl() {
        let text = b"solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid";
        assert_eq!(load("a.stl", text).expect("stl").triangles(), 1);
        let mut bin = vec![0u8; 80];
        bin.extend(1u32.to_le_bytes());
        for v in [0.0f32, 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0.] {
            bin.extend(v.to_le_bytes());
        }
        bin.extend([0, 0]);
        assert_eq!(load("b.STL", &bin).expect("stl").triangles(), 1);
    }
}
