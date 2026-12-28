// Measures what a theme costs per image (drawing without sensors). Called with paths to .detheme.
fn main() {
    for path in std::env::args().skip(1) {
        let pkg = de_theme::Package::load(std::path::Path::new(&path)).expect("laden");
        let mut r = de_theme::Renderer::new(pkg, true);
        let vals = de_sensors::Readings::new();
        let t = de_theme::clock::now();
        let _ = r.render(&vals, &t);
        let n = 20;
        let s = std::time::Instant::now();
        let mut img = None;
        for _ in 0..n {
            img = Some(r.render(&vals, &t));
        }
        let full = s.elapsed() / n;
        let s = std::time::Instant::now();
        for _ in 0..n {
            img = Some(r.redraw(&vals, &t));
        }
        let redraw = s.elapsed() / n;
        let a = img.unwrap();
        if let Some(dir) = std::env::var_os("DE_OUT") {
            let name = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&path)
                .replace(".detheme", ".png");
            a.save(std::path::Path::new(&dir).join(name))
                .expect("speichern");
        }
        let b = a.clone();
        let s = std::time::Instant::now();
        for _ in 0..n {
            assert!(std::hint::black_box(&a) == std::hint::black_box(&b));
        }
        let cmp = s.elapsed() / n;
        println!(
            "{}: {}x{} render {full:?} redraw {redraw:?} vergleichen {cmp:?} anim {} refresh {} ms",
            path.rsplit(['/', '\\']).next().unwrap_or(&path),
            a.width(),
            a.height(),
            r.animated(),
            r.refresh_ms()
        );
    }
}
