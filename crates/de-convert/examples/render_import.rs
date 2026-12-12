// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: beliebiges fremdes Theme umwandeln, mit Beispielwerten zeichnen und
//! den Bericht ausgeben. `cargo run -p de-convert --example render_import -- <datei> <ausgabe.png>`

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, out) = (&a[1], &a[2]);
    let i = de_convert::import(std::path::Path::new(src)).expect("umwandeln");
    for e in &i.report.entries {
        eprintln!("{:?}  {}: {}", e.status, e.element, e.de);
    }
    let mut r = de_theme::Renderer::new(i.package, true);
    let t = de_theme::clock::now();
    let img = r.render(&de_convert::sample_values(), &t);
    img.save(out).expect("speichern");
}
