// Misst nur die Kosten der Gerätesuche (Auflisten von USB, COM-Ports und Prozessen).
// Sendet nichts an Geräte.
fn main() {
    let cat = de_devices::catalog::Catalog::builtin();
    let n = 20;
    let t = std::time::Instant::now();
    for _ in 0..n {
        let _ = de_devices::usb::discover(&cat);
    }
    let usb = t.elapsed() / n;
    let t = std::time::Instant::now();
    for _ in 0..n {
        let _ = de_devices::serial_displays::discover(&cat);
    }
    let ser = t.elapsed() / n;
    let t = std::time::Instant::now();
    for _ in 0..n {
        let _ = de_devices::procs::vendor_apps_running();
    }
    let pr = t.elapsed() / n;
    println!("usb {usb:?}  serial {ser:?}  procs {pr:?}");
}
