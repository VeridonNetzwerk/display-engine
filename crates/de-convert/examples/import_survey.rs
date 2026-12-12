// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: alle Themes unter einem Ordner umwandeln und zählen, was verloren
//! geht oder angenähert wird (Element ohne Nummer + Grund).
use std::collections::BTreeMap;

fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if !p.ends_with("@eaDir") {
                walk(&p, out);
            }
        } else if de_convert::detect(&p).is_some() {
            out.push(p);
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut files = Vec::new();
    walk(std::path::Path::new(&a[1]), &mut files);
    let mut lost: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut approx: BTreeMap<String, usize> = BTreeMap::new();
    let mut failed = Vec::new();
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        match de_convert::import(f) {
            Ok(i) => {
                for e in &i.report.entries {
                    let el: String = e
                        .element
                        .split_whitespace()
                        .filter(|w| !w.starts_with('#'))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let k = format!("{el} — {}", e.de);
                    match e.status {
                        de_convert::Status::Lost => lost.entry(k).or_default().push(name.clone()),
                        de_convert::Status::Approx => *approx.entry(k).or_default() += 1,
                        _ => {}
                    }
                }
            }
            Err(e) => failed.push(format!("{name}: {}", e.message(true))),
        }
    }
    println!("{} Dateien, {} nicht lesbar", files.len(), failed.len());
    for f in &failed {
        println!("  FEHLER {f}");
    }
    println!("\nVERLOREN:");
    let mut v: Vec<_> = lost.into_iter().collect();
    v.sort_by_key(|(_, f)| std::cmp::Reverse(f.len()));
    for (k, f) in v {
        println!(
            "{:4}× {k}   [{}]",
            f.len(),
            f.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
        );
    }
    println!("\nANGENÄHERT:");
    let mut v: Vec<_> = approx.into_iter().collect();
    v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    for (k, n) in v.iter().take(60) {
        println!("{n:4}× {k}");
    }
}
