// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: Elemente einer `.turtheme` mit ihren einfachen Feldern ausgeben.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let only: Vec<usize> = a.iter().skip(2).filter_map(|x| x.parse().ok()).collect();
    let g = de_convert::nrbf::parse(&bytes).unwrap();
    let root = g.root().unwrap();
    let list = g
        .obj(root, "GraphList")
        .map(|l| g.list(l))
        .unwrap_or_default();
    for (i, it) in list.iter().enumerate() {
        if !only.is_empty() && !only.contains(&(i + 1)) {
            continue;
        }
        println!("#{} {}", i + 1, it.class);
        for (k, v) in &it.members {
            let v = g.resolve(v);
            let s = match v {
                de_convert::nrbf::Value::Object(o) => {
                    let inner: Vec<String> = o
                        .members
                        .iter()
                        .map(|(k2, v2)| {
                            let d = format!("{:?}", g.resolve(v2));
                            format!(
                                "{}={}",
                                k2.trim_start_matches('<').split('>').next().unwrap_or(k2),
                                &d[..d.len().min(40)]
                            )
                        })
                        .collect();
                    format!(
                        "{} {{{}}}",
                        o.class.rsplit('.').next().unwrap_or(""),
                        inner.join(", ")
                    )
                }
                other => format!("{other:?}"),
            };
            let k = k.trim_start_matches('<').split('>').next().unwrap_or(k);
            println!("   {k} = {}", &s[..s.len().min(220)]);
        }
    }
}
