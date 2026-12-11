// SPDX-License-Identifier: GPL-3.0-or-later
//! Entwicklerwerkzeug: `.data` umwandeln, mit Beispielwerten zeichnen und die Zeichenzellen
//! der Werte aus der Datei (posX/posY, interval × strLen, H) rot darüberlegen; doppelt groß.
use de_convert::nrbf::{Graph, Object, Value};

fn list<'a>(g: &'a Graph, o: &'a Object, n: &str) -> Vec<&'a Object> {
    match g.get(o, n) {
        Value::Object(l) => g.list(l),
        _ => Vec::new(),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let g = de_convert::nrbf::parse(&bytes).unwrap();
    let root = g.root().unwrap();
    let imp = de_convert::import(std::path::Path::new(&a[1])).unwrap();
    let img = de_theme::Renderer::new(imp.package.clone(), true)
        .render(&de_convert::sample_values(), &de_theme::clock::now());
    let mut img = image::imageops::resize(
        &img,
        img.width() * 2,
        img.height() * 2,
        image::imageops::FilterType::Nearest,
    );
    let mut boxr = |x: i64, y: i64, w: i64, h: i64, c: [u8; 4]| {
        for (px, py) in (x..x + w)
            .flat_map(|px| [(px, y), (px, y + h - 1)])
            .chain((y..y + h).flat_map(|py| [(x, py), (x + w - 1, py)]))
        {
            if px >= 0 && py >= 0 && (px as u32) < img.width() / 2 && (py as u32) < img.height() / 2
            {
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    img.put_pixel(px as u32 * 2 + dx, py as u32 * 2 + dy, image::Rgba(c));
                }
            }
        }
    };
    for grp in list(&g, root, "groupList") {
        for it in list(&g, grp, "itemList") {
            if g.bool(it, "enabled") == Some(false) {
                continue;
            }
            let f = g.obj(it, "fontType").unwrap();
            let (x, y) = (
                g.int(it, "posX").unwrap_or(0),
                g.int(it, "posY").unwrap_or(0),
            );
            let (iv, h) = (
                g.int(f, "interval").unwrap_or(0),
                g.int(f, "H").unwrap_or(0),
            );
            let n = g.int(it, "strLen").unwrap_or(0).max(1);
            boxr(x, y, iv * n, h, [255, 0, 0, 255]);
            println!(
                "{:12} x{x} y{y} cells {n}×{iv} h{h} value {:?}",
                g.str(it, "itemName").unwrap_or(""),
                g.str(it, "valueStr")
            );
        }
    }
    for arc in list(&g, root, "archList") {
        if g.bool(arc, "enabled") == Some(false) {
            continue;
        }
        let (x, y) = (
            g.int(arc, "posX").unwrap_or(0),
            g.int(arc, "posY").unwrap_or(0),
        );
        let r = g.int(arc, "archR").unwrap_or(0);
        boxr(x, y, r, r, [0, 255, 0, 255]);
        println!(
            "arc {:?} x{x} y{y} r{r} off {:?}/{:?} w {:?}",
            g.str(arc, "itemName"),
            g.int(arc, "offsetX"),
            g.int(arc, "offsetY"),
            g.float(arc, "archWidth")
        );
    }
    img.save(&a[2]).unwrap();
    if a.len() > 3 {
        for k in ["osdImg", "backImg"] {
            if let Some(b) = g.bitmap(root, k) {
                std::fs::write(format!("{}-{k}.png", a[3]), b).unwrap();
            }
        }
    }
    println!("{}", imp.report.to_text(true));
}
