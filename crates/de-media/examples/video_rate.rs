// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeigt Größe und Bildabstand der ersten Bilder eines Videos.
fn main() {
    let p = std::path::PathBuf::from(std::env::args().nth(1).expect("Datei angeben"));
    let mut s = de_media::open(&p).expect("öffnen");
    for _ in 0..8 {
        let f = s.next_frame().expect("Bild");
        println!("{:?} {:?}", f.image.dimensions(), f.delay);
    }
}
