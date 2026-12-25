// SPDX-License-Identifier: GPL-3.0-or-later
//! Schlüsselbilder und 3D-Objekte vom Speichern bis zum fertigen Bild.

use de_theme::anim::Key;
use de_theme::edit;
use de_theme::{Package, Renderer};

fn theme() -> Package {
    let mut theme = edit::blank(320, 80, "Probe");
    theme.canvas.background = "#000000".into();
    let layer = edit::new_layer("model", &theme.canvas).expect("3D");
    theme.layers.push(layer.into());
    theme.layers[0].fx.keys = vec![
        Key {
            x: -0.3,
            ..Key::default()
        },
        Key {
            t: 2.0,
            x: 0.3,
            ..Key::default()
        },
    ];
    Package::from_files(
        [(
            "theme.json".to_string(),
            serde_json::to_vec(&theme).expect("json"),
        )]
        .into(),
    )
    .expect("gültig")
}

/// Mittlere Spalte aller sichtbaren Bildpunkte.
fn centre(r: &mut Renderer, secs: f64) -> f32 {
    r.set_anim_time(secs);
    let img = r.redraw(&Default::default(), &de_theme::clock::now());
    let lit: Vec<u32> = img
        .enumerate_pixels()
        .filter(|(_, _, p)| p.0[2] > 40)
        .map(|(x, _, _)| x)
        .collect();
    assert!(!lit.is_empty(), "nichts zu sehen");
    lit.iter().sum::<u32>() as f32 / lit.len() as f32
}

#[test]
fn keyframes_move_a_3d_object_and_loop() {
    let mut r = Renderer::new(theme(), true);
    assert!(r.animated());
    let (start, end) = (centre(&mut r, 0.0), centre(&mut r, 2.0));
    assert!(end - start > 150.0, "{start} → {end}");
    // Zeitleiste: 4 Sekunden, danach von vorn.
    assert!((centre(&mut r, 4.5) - centre(&mut r, 0.5)).abs() < 2.0);
}

#[test]
fn rejects_unsorted_keys_and_unknown_shapes() {
    let mut p = theme();
    p.theme.layers[0].fx.keys.reverse();
    assert!(p.validate().is_err());
    let mut p = theme();
    assert!(edit::set_field(&mut p.theme, Some(0), "shape", "teapot").is_err());
    assert!(edit::set_field(&mut p.theme, Some(0), "src", "assets/x.exe").is_err());
    p.validate().expect("unverändert gültig");
}
