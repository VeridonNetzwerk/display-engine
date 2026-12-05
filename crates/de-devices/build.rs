// SPDX-License-Identifier: GPL-3.0-or-later
//! Bettet alle Katalog-Dateien aus `catalog/` in das Programm ein.
use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../catalog");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    for vendor in fs::read_dir(&root).expect("catalog/ fehlt") {
        let vendor = vendor.unwrap().path();
        if !vendor.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", vendor.display());
        for f in fs::read_dir(&vendor).unwrap() {
            let p = f.unwrap().path();
            if p.extension().is_some_and(|e| e == "toml") {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut code = String::from("pub(crate) static BUILTIN: &[(&str, &str)] = &[\n");
    for p in files {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let abs = fs::canonicalize(&p).unwrap();
        code.push_str(&format!(
            "    ({name:?}, include_str!({:?})),\n",
            abs.display().to_string()
        ));
    }
    code.push_str("];\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("builtin_catalog.rs"),
        code,
    )
    .unwrap();
}
