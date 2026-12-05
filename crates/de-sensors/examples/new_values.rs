// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeigt Lautstärke, freien RAM, Laufwerkstemperaturen und Namen dieses PCs.
fn main() {
    let mut h = de_sensors::Hub::new();
    println!("PawnIO: {:?}", de_sensors::cpu_driver());
    let mut ids: Vec<String> = vec![
        "mem.free".into(),
        "audio.volume".into(),
        "cpu.temp".into(),
        "cpu.power".into(),
        "game.fps".into(),
    ];
    ids.extend((0..8).map(|n| format!("drive.{n}.temp")));
    let _ = h.read(&ids);
    std::thread::sleep(std::time::Duration::from_millis(500));
    for (k, v) in h.read(&ids) {
        println!("{k} = {v}");
    }
    for k in ["cpu.name", "gpu.name", "mem.name"] {
        println!("{k} = {:?}", de_sensors::system_text(k));
    }
}
