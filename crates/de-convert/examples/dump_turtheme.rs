// SPDX-License-Identifier: GPL-3.0-or-later
//! Outputs the fields of a `.turtheme` file (without image data). For inspection only.
//!
//! `cargo run -p de-convert --example dump_turtheme -- <file>`

use de_convert::nrbf::{Graph, Value};

fn show(g: &Graph, v: &Value, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    match g.resolve(v) {
        Value::Object(o) => {
            out.push_str(&format!("<{}>\n", o.class));
            if depth > 6 {
                return;
            }
            for (k, m) in &o.members {
                out.push_str(&format!("{pad}  {k}: "));
                show(g, m, depth + 1, out);
            }
        }
        Value::Array(a) => {
            out.push_str(&format!("[{}]\n", a.len()));
            for (i, m) in a.iter().enumerate().take(64) {
                if matches!(g.resolve(m), Value::Null) {
                    continue;
                }
                out.push_str(&format!("{pad}  [{i}] "));
                show(g, m, depth + 1, out);
            }
        }
        Value::Bytes(b) => out.push_str(&format!("<{} Bytes>\n", b.len())),
        Value::Str(s) => out.push_str(&format!("{s:?}\n")),
        other => out.push_str(&format!("{other:?}\n")),
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("Datei angeben");
    let bytes = std::fs::read(&path).expect("lesen");
    let g = de_convert::nrbf::parse(&bytes).expect("NRBF");
    let mut out = String::new();
    show(&g, &Value::Ref(g.root), 0, &mut out);
    print!("{out}");
    // Optional: save the bitmap of the first element ("Animation") and the preview image.
    if let Some(dir) = std::env::args().nth(2) {
        let root = g.root().unwrap();
        if let Some(b) = g.bitmap(root, "themePic") {
            std::fs::write(format!("{dir}/themePic.png"), b).unwrap();
        }
        let list = g
            .obj(root, "GraphList")
            .map(|l| g.list(l))
            .unwrap_or_default();
        for (i, it) in list.iter().enumerate() {
            if let Some(b) = g.bitmap(it, "O_bitmap") {
                std::fs::write(format!("{dir}/item{i}.png"), b).unwrap();
            }
        }
    }
}
