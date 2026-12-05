// SPDX-License-Identifier: GPL-3.0-or-later
//! Fenster des virtuellen Displays (Phase 0, wird in Phase 2 durch die Slint-Oberfläche ersetzt).

use de_devices::catalog::Model;
pub use de_render::preview::preview_image;
use image::{RgbaImage, imageops};
use minifb::{Key, Window, WindowOptions};

const MAX_W: u32 = 1600;
const MAX_H: u32 = 800;

pub fn run(model: &Model, preview: &RgbaImage) -> Result<(), String> {
    let (w, h) = preview.dimensions();
    let scale = (MAX_W as f32 / w as f32)
        .min(MAX_H as f32 / h as f32)
        .min(1.0);
    let shown = if scale < 1.0 {
        imageops::resize(
            preview,
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
            imageops::FilterType::Triangle,
        )
    } else {
        preview.clone()
    };
    let (sw, sh) = shown.dimensions();
    let buffer: Vec<u32> = shown
        .pixels()
        .map(|p| (p.0[0] as u32) << 16 | (p.0[1] as u32) << 8 | p.0[2] as u32)
        .collect();
    let title = format!(
        "Virtuelles Display – {} {} ({}×{}, {}) – Esc schließt",
        model.vendor,
        model.name,
        model.framebuffer.width,
        model.framebuffer.height,
        model.status.label_de()
    );
    let mut window = Window::new(&title, sw as usize, sh as usize, WindowOptions::default())
        .map_err(|e| format!("Fenster lässt sich nicht öffnen: {e}"))?;
    window.set_target_fps(15);
    while window.is_open() && !window.is_key_down(Key::Escape) {
        window
            .update_with_buffer(&buffer, sw as usize, sh as usize)
            .map_err(|e| format!("Fenster lässt sich nicht zeichnen: {e}"))?;
    }
    Ok(())
}
