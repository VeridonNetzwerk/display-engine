// SPDX-License-Identifier: GPL-3.0-or-later
//! Memory requirement per sensor source (development only): `sensor_mem cpu.load gpu.temp …`
fn main() {
    let ids: Vec<String> = std::env::args().skip(1).collect();
    let mut hub = de_sensors::Hub::new();
    for _ in 0..3 {
        let r = hub.read(&ids);
        println!("{r:?}");
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    std::thread::sleep(std::time::Duration::from_secs(3));
}
