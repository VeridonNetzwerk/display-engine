// SPDX-License-Identifier: GPL-3.0-or-later
//! Painted landscape behind the window (day and night, own graphics).
//!
//! The images are stored as JPEG in the program and are only unpacked when the window is opened.
//! This keeps the exe small.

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

/// Put both scenes into the window.
pub fn apply(w: &AppWindow) {
    let g = w.global::<Scene>();
    g.set_day(load(include_bytes!("../ui/scene-day.jpg")));
    g.set_night(load(include_bytes!("../ui/scene-night.jpg")));
}
