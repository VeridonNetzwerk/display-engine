// SPDX-License-Identifier: GPL-3.0-or-later
//! Wandelt alle Theme-Dateien unter einem Ordner probeweise um und zählt, was angenähert oder
//! verloren ist (nach Grund). `cargo run -p de-convert --example report_all -- <ordner>`

use de_convert::report::Status;
use std::collections::BTreeMap;

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if de_convert::detect(&p).is_some() {
            out.push(p);
        }
    }
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("Ordner angeben"));
    let mut files = Vec::new();
    walk(&dir, &mut files);
    let (mut taken, mut approx, mut lost) = (0, 0, 0);
    let mut why: BTreeMap<(String, String), u32> = BTreeMap::new();
    for f in &files {
        match de_convert::import(f) {
            Ok(i) => {
                for e in &i.report.entries {
                    let kind = match e.status {
                        Status::Taken => {
                            taken += 1;
                            continue;
                        }
                        Status::Approx => {
                            approx += 1;
                            "angenähert"
                        }
                        Status::Lost => {
                            lost += 1;
                            "verloren"
                        }
                    };
                    let el = e
                        .element
                        .split_whitespace()
                        .skip(1)
                        .collect::<Vec<_>>()
                        .join(" ");
                    *why.entry((format!("{kind}: {}", e.de), el)).or_default() += 1;
                }
            }
            Err(e) => println!("FEHLER {}: {e}", f.display()),
        }
    }
    println!(
        "{} Dateien: {taken} übernommen, {approx} angenähert, {lost} verloren",
        files.len()
    );
    let mut v: Vec<_> = why.into_iter().collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.1));
    for ((w, el), n) in v {
        println!("{n:4}  {w}  [{el}]");
    }
}
