// SPDX-License-Identifier: GPL-3.0-or-later
//! Jede Einstellung, die der Editor anzeigt, muss sich unverändert zurückschreiben lassen.
//! `DE_THEME_DIR=… cargo test -p de-theme --test editor_roundtrip -- --ignored --nocapture`

use de_theme::edit::{self, FieldKind};

#[test]
#[ignore = "braucht DE_THEME_DIR mit .detheme-Dateien"]
fn every_shown_value_can_be_written_back() {
    let Ok(dir) = std::env::var("DE_THEME_DIR") else {
        return;
    };
    let mut themes = 0;
    let mut problems = std::collections::BTreeMap::<String, (usize, String)>::new();
    for file in std::fs::read_dir(dir).expect("Ordner") {
        let path = file.expect("Eintrag").path();
        if path.extension().is_none_or(|e| e != "detheme") {
            continue;
        }
        let pkg = match de_theme::Package::load(&path) {
            Ok(p) => p,
            Err(e) => {
                problems.insert(format!("öffnen: {e}"), (1, path.display().to_string()));
                continue;
            }
        };
        themes += 1;
        let theme = pkg.theme;
        let sensors: Vec<String> = Vec::new();
        for (i, l) in theme.layers.iter().enumerate() {
            let fields = edit::layer_fields(&l.layer, &theme.canvas, &sensors)
                .into_iter()
                .chain(edit::fx_fields(l, &theme.properties, &theme.canvas));
            for f in fields {
                // Dateien wählt man über den Dialog.
                if matches!(
                    f.kind,
                    FieldKind::Image | FieldKind::Video | FieldKind::Audio
                ) {
                    continue;
                }
                let mut t = theme.clone();
                let what = match edit::set_field(&mut t, Some(i), f.key, &f.value) {
                    Err(e) => format!("{}: {e:?}", f.key),
                    // Pixelwerte dürfen um Rundungen abweichen, sonst nichts.
                    Ok(()) if !close(&t, &theme) => format!("{}: geändert", f.key),
                    Ok(()) => continue,
                };
                let e = problems.entry(what).or_insert((0, String::new()));
                e.0 += 1;
                e.1 = format!("{} Ebene {i} Wert „{}“", path.display(), f.value);
            }
        }
    }
    println!("{themes} Themes geprüft");
    for (k, (n, example)) in &problems {
        println!("{n} × {k}  z. B. {example}");
    }
    assert!(
        problems.is_empty(),
        "{} Arten von Problemen",
        problems.len()
    );
}

/// Gleich bis auf die Rundung der angezeigten Werte (zwei Nachkommastellen).
fn close(a: &de_theme::Theme, b: &de_theme::Theme) -> bool {
    fn walk(a: &serde_json::Value, b: &serde_json::Value) -> bool {
        use serde_json::Value as V;
        match (a, b) {
            (V::Number(x), V::Number(y)) => {
                (x.as_f64().unwrap_or(0.0) - y.as_f64().unwrap_or(0.0)).abs() < 0.006
            }
            (V::Array(x), V::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(x, y)| walk(x, y))
            }
            (V::Object(x), V::Object(y)) => {
                x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| walk(v, w)))
            }
            _ => a == b,
        }
    }
    walk(
        &serde_json::to_value(a).expect("json"),
        &serde_json::to_value(b).expect("json"),
    )
}
