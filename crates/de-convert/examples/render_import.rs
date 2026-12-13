// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: beliebiges fremdes Theme umwandeln, mit Beispielwerten zeichnen und
//! den Bericht ausgeben. `cargo run -p de-convert --example render_import -- <datei> <ausgabe.png>
//! [sensor=wert …]` (eigene Werte, z. B. `cpu.load=72`, um mit einem Vorschaubild zu vergleichen)

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, out) = (&a[1], &a[2]);
    let i = de_convert::import(std::path::Path::new(src)).expect("umwandeln");
    for e in &i.report.entries {
        eprintln!("{:?}  {}: {}", e.status, e.element, e.de);
    }
    let mut r = de_theme::Renderer::new(i.package, true);
    let t = de_theme::clock::now();
    let mut values = de_convert::sample_values();
    for kv in &a[3..] {
        if let Some((k, v)) = kv.split_once('=')
            && let Ok(v) = v.parse::<f64>()
        {
            values.insert(k.to_string(), v);
        }
    }
    let img = r.render(&values, &t);
    img.save(out).expect("speichern");
}
