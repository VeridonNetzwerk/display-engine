// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: Felder einer alten TURZX-`.data` ausgeben (Wurzel, Gruppen, Listen).
use de_convert::nrbf::{Graph, Object, Value};

fn show(g: &Graph, o: &Object, ind: &str, depth: usize) {
    for (k, v) in &o.members {
        let k = k.trim_start_matches('<').split('>').next().unwrap_or(k);
        match g.resolve(v) {
            Value::Object(c) if depth < 4 => {
                let list = g.list(c);
                if !list.is_empty() || c.class.contains("List") {
                    println!(
                        "{ind}{k}: [{}] {}",
                        list.len(),
                        c.class.rsplit('.').next().unwrap_or("")
                    );
                    for (i, it) in list.iter().enumerate() {
                        println!("{ind}  [{i}] {}", it.class.rsplit('.').next().unwrap_or(""));
                        show(g, it, &format!("{ind}    "), depth + 1);
                    }
                } else if c.class.contains("Bitmap") {
                    println!("{ind}{k}: Bitmap");
                } else {
                    println!("{ind}{k}: {}", c.class.rsplit('.').next().unwrap_or(""));
                    show(g, c, &format!("{ind}  "), depth + 1);
                }
            }
            other => {
                let s = format!("{other:?}");
                println!("{ind}{k} = {}", &s[..s.len().min(90)]);
            }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let g = de_convert::nrbf::parse(&bytes).unwrap();
    let root = g.root().unwrap();
    println!("{}", root.class);
    show(&g, root, "", 0);
}
