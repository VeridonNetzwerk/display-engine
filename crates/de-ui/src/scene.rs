// SPDX-License-Identifier: GPL-3.0-or-later
//! Gemalte Landschaft hinter dem Fenster (Tag und Nacht, eigene Grafik).
//!
//! Die Bilder liegen als JPEG im Programm und werden erst beim Öffnen des Fensters
//! entpackt. So bleibt die Exe klein.

use crate::{AppWindow, Scene};
use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer};

fn load(bytes: &[u8]) -> Image {
    match image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg) {
        Ok(img) => {
            let img = img.to_rgb8();
            let buf = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                img.as_raw(),
                img.width(),
                img.height(),
            );
            Image::from_rgb8(buf)
        }
        Err(_) => Image::default(),
    }
}

/// Beide Szenen ins Fenster geben.
pub fn apply(w: &AppWindow) {
    let g = w.global::<Scene>();
    g.set_day(load(include_bytes!("../ui/scene-day.jpg")));
    g.set_night(load(include_bytes!("../ui/scene-night.jpg")));
}
