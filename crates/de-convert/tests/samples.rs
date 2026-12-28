// SPDX-License-Identifier: GPL-3.0-or-later
//! Checks the import against real external themes, if available locally.
//! `DE_SAMPLES` points to a folder; within it, a recursive search is performed for `.turtheme`, `.data`
//! `theme.yaml`, `theme.json` and `.bezeltheme`. Without the variable, the test is skipped.

use std::path::{Path, PathBuf};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if de_convert::detect(&p).is_some()
            && (p
                .file_name()
                .is_some_and(|n| n == "theme.yaml" || n == "theme.json")
                || p.extension()
                    .is_some_and(|x| x == "turtheme" || x == "data" || x == "bezeltheme"))
        {
            out.push(p);
        }
    }
}

#[test]
fn real_samples_import() {
    let Ok(root) = std::env::var("DE_SAMPLES") else {
        eprintln!("DE_SAMPLES nicht gesetzt – übersprungen");
        return;
    };
    let mut files = Vec::new();
    collect(Path::new(&root), &mut files);
    if std::env::var("DE_VERBOSE").is_ok() {
        for f in &files {
            println!("-- {}", f.display());
        }
    }
    let (mut ok, mut bad) = (0, Vec::new());
    let (mut t, mut a, mut l) = (0, 0, 0);
    for f in &files {
        match de_convert::import(f) {
            Ok(i) => {
                ok += 1;
                let c = i.report.counts();
                t += c.0;
                a += c.1;
                l += c.2;
                if std::env::var("DE_VERBOSE").is_ok() {
                    println!("== {}\n{}", f.display(), i.report.to_text(true));
                }
            }
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    println!(
        "{ok} von {} gelesen; Elemente: {t} übernommen, {a} angenähert, {l} verloren",
        files.len()
    );
    for b in &bad {
        println!("FEHLER {b}");
    }
    assert!(!files.is_empty());
}
