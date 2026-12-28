// SPDX-License-Identifier: GPL-3.0-or-later
//! Package to share on "Discover": theme with still image and short preview animation.

/// Theme file with freshly rendered preview image (as in the editor) as bytes.
pub fn package_with_preview(
    path: &std::path::Path,
    license: &str,
    tags: Option<&[String]>,
    german: bool,
) -> Result<Vec<u8>, String> {
    let mut pkg = de_theme::Package::load(path).map_err(|e| e.to_string())?;
    // On "Discover" every theme is listed under the same license; the file says so too.
    pkg.theme.meta.license = license.to_string();
    // Keywords chosen when sharing are also in the file.
    if let Some(tags) = tags {
        pkg.theme.meta.tags = tags.to_vec();
    }
    let img = still(&pkg, german);
    // Full size: "Discover" also shows the image large (full view).
    let png = de_theme::preview_png(&img);
    // Short animation for "Discover" (only if something moves).
    let gif = preview_gif(&pkg, german);
    let tmp = std::env::temp_dir().join(format!(
        "display-engine-share-{}.detheme",
        std::process::id()
    ));
    pkg.save_with_previews(&tmp, Some(&png), gif.as_deref())
        .map_err(|e| e.to_string())?;
    let data = std::fs::read(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    data
}

/// Still image with example values (otherwise only "–" would be shown everywhere); trends already
/// have a past.
fn still(pkg: &de_theme::Package, german: bool) -> image::RgbaImage {
    let mut r = de_theme::Renderer::new(pkg.clone(), german);
    r.set_media(Some(de_sensors::media::NowPlaying::demo()));
    let mut videos = crate::theme_video::VideoLayers::open(&r);
    let sensors = r.sensors();
    let now = de_theme::clock::now();
    videos.update(&mut r, std::time::Duration::from_millis(500));
    warm(&mut r, &sensors);
    r.render(&demo_values(&sensors, 6.0), &now)
}

/// Fills the history of the graphs with example values.
pub fn warm(r: &mut de_theme::Renderer, sensors: &[String]) {
    let now = de_theme::clock::now();
    for k in 0..120 {
        r.render(&demo_values(sensors, f64::from(k) / 4.0), &now);
    }
}

pub(crate) fn demo_values<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    t: f64,
) -> de_sensors::Readings {
    ids.into_iter()
        .map(|id| (id.clone(), demo_value(id, t)))
        .collect()
}

/// Frames per second and length of the preview animation.
const ANIM_FPS: u32 = 12;
pub const ANIM_FRAMES: u32 = 36;
/// Long side of the animation in pixels (tile and full view on "Discover").
const ANIM_LONG: u32 = 640;
/// The animation is not uploaded any larger (otherwise only the still image).
const ANIM_MAX_BYTES: usize = 4 << 20;

/// Example value of a sensor at time `t` (seconds): fluctuating calmly, offset per sensor, so that
/// bars, rings and curves come alive in the preview.
fn demo_value(id: &str, t: f64) -> f64 {
    if id.ends_with(".progress") {
        return 83.0 / 214.0 * 100.0;
    }
    use de_sensors::Unit;
    let phase = id
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as f64;
    let w = (t * std::f64::consts::TAU / 3.0 + phase).sin();
    let total = id.ends_with(".total");
    match de_sensors::unit_of(id) {
        Some(Unit::Percent) => 45.0 + 30.0 * w,
        Some(Unit::Celsius) => 52.0 + 12.0 * w,
        Some(Unit::Mhz) => 3800.0 + 600.0 * w,
        Some(Unit::Watt) => 120.0 + 45.0 * w,
        Some(Unit::Rpm) => 1400.0 + 300.0 * w,
        Some(Unit::Fps) => 120.0 + 25.0 * w,
        Some(Unit::Volt) => 1.2 + 0.05 * w,
        Some(Unit::Kmh) => 14.0 + 5.0 * w,
        Some(Unit::PerMinute) => 180.0 + 40.0 * w,
        Some(Unit::Seconds) => 5.0 * 3600.0 + t,
        Some(Unit::BytesPerSec) => 25e6 + 20e6 * w,
        Some(Unit::Bytes) if total => 32e9,
        Some(Unit::Bytes) => 14e9 + 3e9 * w,
        None => 50.0 + 30.0 * w,
    }
}

/// Time `secs` seconds after `base` (only seconds, minutes and hours keep running).
pub fn time_after(base: &de_theme::clock::LocalTime, secs: u32) -> de_theme::clock::LocalTime {
    let mut t = *base;
    let s = t.second as u32 + secs;
    t.second = (s % 60) as u8;
    let m = t.minute as u32 + s / 60;
    t.minute = (m % 60) as u8;
    t.hour = ((t.hour as u32 + m / 60) % 24) as u8;
    t
}

/// Short preview animation as GIF (endless loop). `None` if nothing moves or the file would become
/// too large.
pub fn preview_gif(pkg: &de_theme::Package, german: bool) -> Option<Vec<u8>> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame};
    let mut r = de_theme::Renderer::new(pkg.clone(), german);
    r.set_media(Some(de_sensors::media::NowPlaying::demo()));
    // Videos in the theme play along in the preview (as on the display).
    let mut videos = crate::theme_video::VideoLayers::open(&r);
    let sensors = r.sensors();
    let base = de_theme::clock::now();
    let (w, h) = r.size();
    let scale = (ANIM_LONG as f32 / w.max(h).max(1) as f32).min(1.0);
    let (sw, sh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    // With key images show a whole round of the timeline (up to twice as long).
    let keyed = pkg.theme.layers.iter().any(|l| l.fx.keys.len() > 1);
    let count = if keyed {
        ((pkg.theme.canvas.duration * ANIM_FPS as f32).round() as u32)
            .clamp(ANIM_FRAMES, ANIM_FRAMES * 2)
    } else {
        ANIM_FRAMES
    };
    // Trends already have a past, otherwise the graphs stay empty in the preview.
    warm(&mut r, &sensors);
    let mut frames = Vec::with_capacity(count as usize);
    for k in 0..count {
        let t = k as f64 / ANIM_FPS as f64;
        let values = demo_values(&sensors, t);
        r.set_anim_time(t);
        videos.update(&mut r, std::time::Duration::from_secs_f64(t));
        let img = r.redraw(&values, &time_after(&base, k / ANIM_FPS));
        let img = if scale < 1.0 {
            image::imageops::resize(&img, sw, sh, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        frames.push(img);
    }
    // Without motion the still image is enough.
    if frames.windows(2).all(|p| p[0] == p[1]) {
        return None;
    }
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new_with_speed(&mut out, 10);
        enc.set_repeat(Repeat::Infinite).ok()?;
        let delay = Delay::from_numer_denom_ms(1000, ANIM_FPS);
        for f in frames {
            enc.encode_frame(Frame::from_parts(f, 0, 0, delay)).ok()?;
        }
    }
    (out.len() <= ANIM_MAX_BYTES).then_some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn still_shows_sample_values() {
        let mut theme = de_theme::edit::blank(800, 200, "Test");
        theme.layers.push(
            de_theme::edit::new_layer("sensor", &theme.canvas)
                .unwrap()
                .into(),
        );
        let pkg = de_theme::Package {
            theme,
            assets: Default::default(),
        };
        let empty = de_theme::Renderer::new(pkg.clone(), false)
            .render(&Default::default(), &de_theme::clock::now());
        assert_ne!(super::still(&pkg, false), empty);
    }
}
