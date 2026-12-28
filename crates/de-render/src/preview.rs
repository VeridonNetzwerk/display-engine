// SPDX-License-Identifier: GPL-3.0-or-later
//! Preview: the image-storage image as it appears on the display.

use crate::{ColorFix, Rotation, framebuffer_to_design, visible_in_design};
use de_devices::catalog::Model;
use image::RgbaImage;

/// The image exactly as it appears on the display: design orientation, only the visible area (the
/// hidden edge is removed), with color correction and brightness.
pub fn preview_image(
    model: &Model,
    fb_img: &RgbaImage,
    rot: Rotation,
    brightness: u8,
    color: Option<&ColorFix>,
) -> RgbaImage {
    let img = framebuffer_to_design(fb_img, rot);
    let vis = visible_in_design(model.visible, model.framebuffer, rot);
    let (w, h) = (
        vis.width.min(img.width().saturating_sub(vis.x)),
        vis.height.min(img.height().saturating_sub(vis.y)),
    );
    let mut img = if (vis.x, vis.y, w, h) == (0, 0, img.width(), img.height()) {
        img
    } else {
        image::imageops::crop_imm(&img, vis.x, vis.y, w.max(1), h.max(1)).to_image()
    };
    if let Some(fix) = color {
        fix.apply(&mut img);
    }
    if brightness < 100 {
        let f = brightness as u32;
        for px in img.pixels_mut() {
            for c in px.0.iter_mut().take(3) {
                *c = (*c as u32 * f / 100) as u8;
            }
        }
    }
    img
}
