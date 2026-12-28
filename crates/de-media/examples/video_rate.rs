// SPDX-License-Identifier: GPL-3.0-or-later
//! Shows the size and image spacing of the first images of a video.
fn main() {
    let p = std::path::PathBuf::from(std::env::args().nth(1).expect("Specify file"));
    let mut s = de_media::open(&p).expect("open");
    for _ in 0..8 {
        let f = s.next_frame().expect("Image");
        println!("{:?} {:?}", f.image.dimensions(), f.delay);
    }
}
