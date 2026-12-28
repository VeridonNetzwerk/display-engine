// SPDX-License-Identifier: GPL-3.0-or-later
//! Tile under the mouse (library and "Discover"): the theme starts running immediately with sample
//! values that go back and forth, instead of as a still image. Only themes; images, GIFs and videos
//! stay as they are. Themes not installed from "Discover" are loaded for this into the intermediate
//! folder as with the live preview (with checksum). Only one tile is always running.

use super::*;
use de_core::library::Kind;
use de_media::FrameSource;
use de_ui::theme_src::ThemeSource;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Each tile gets a number; older threads stop as soon as it changes.
static HOVER_GEN: AtomicU64 = AtomicU64::new(0);
/// At most this many images per second.
const MIN_FRAME: Duration = Duration::from_millis(100);
/// Safety limit, in case leaving the tile is not reported.
const MAX_RUN: Duration = Duration::from_secs(600);

/// What belongs to the tile: file (or entry for loading), properties, appearance.
enum Source {
    Path(PathBuf),
    Download(Box<de_ui::store::Entry>),
}

struct Job {
    source: Source,
    props: BTreeMap<String, String>,
    item: Option<de_core::library::Item>,
    color: Option<de_render::ColorFix>,
}

#[derive(Default)]
pub(super) struct State {
    /// Tile for which images are currently being generated ("lib:<id>", "dc:<id>").
    key: String,
}

impl App {
    /// Mouse comes onto a tile (`on`) or leaves it.
    pub(super) fn tile_hover(&mut self, key: String, on: bool) {
        if !on {
            if self.hover.key == key {
                self.hover_stop();
            }
            return;
        }
        if self.hover.key == key {
            return;
        }
        self.hover_stop();
        let Some(job) = self.hover_job(&key) else {
            return;
        };
        self.hover.key = key.clone();
        let run_id = HOVER_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::Builder::new()
            .name("hover".into())
            .spawn(move || run(run_id, key, job))
            .ok();
    }

    fn hover_job(&self, key: &str) -> Option<Job> {
        if let Some(id) = key.strip_prefix("lib:") {
            let item = self.library.get(id.parse().ok()?)?;
            if item.kind != Kind::Theme || !item.path.exists() {
                return None;
            }
            let color = self
                .current_key()
                .map(|k| self.fix_for(&k))
                .filter(|f| !f.is_identity());
            return Some(Job {
                source: Source::Path(item.path.clone()),
                props: item.props.clone(),
                item: Some(item.clone()),
                color,
            });
        }
        let id = key.strip_prefix("dc:")?;
        let source = match self.discover_installed_path(id) {
            Some(p) => Source::Path(p),
            None => Source::Download(Box::new(self.discover_entry(id)?)),
        };
        Some(Job {
            source,
            props: BTreeMap::new(),
            item: None,
            color: None,
        })
    }

    pub(super) fn hover_stop(&mut self) {
        HOVER_GEN.fetch_add(1, Ordering::SeqCst);
        if self.hover.key.is_empty() {
            return;
        }
        self.hover.key.clear();
        if let Some(w) = &self.window {
            w.global::<crate::Vw>().set_hover_shown("".into());
        }
    }

    fn hover_frame(&mut self, run_id: u64, key: String, buf: SharedPixelBuffer<Rgba8Pixel>) {
        if run_id != HOVER_GEN.load(Ordering::SeqCst) || self.hover.key != key {
            return;
        }
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        // Window hidden or another tab (the tile then does not report the leaving).
        let tab = if key.starts_with("lib:") { 0 } else { 1 };
        if !w.window().is_visible() || w.get_tab() != tab {
            self.hover_stop();
            return;
        }
        let g = w.global::<crate::Vw>();
        g.set_hover_frame(slint::Image::from_rgba8(buf));
        if g.get_hover_shown() != key.as_str() {
            g.set_hover_shown(key.into());
        }
    }
}

/// Shrink image like the library tile images: according to the short side. According to the long
/// side there would be too little height from a wide theme, and the tile would stretch it up
/// roughly.
fn shrink(img: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let scale = (de_ui::media::THUMB_SHORT as f32 / w.min(h).max(1) as f32)
        .min(de_ui::media::THUMB_LONG_MAX as f32 / w.max(h).max(1) as f32);
    if scale >= 1.0 {
        return img.clone();
    }
    image::imageops::resize(
        img,
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
        image::imageops::FilterType::Triangle,
    )
}

fn run(run_id: u64, key: String, job: Job) {
    let alive = || HOVER_GEN.load(Ordering::SeqCst) == run_id;
    let path = match job.source {
        Source::Path(p) => p,
        Source::Download(e) => match super::live::download(&e) {
            Ok(p) => p,
            Err(_) => return,
        },
    };
    if !alive() {
        return;
    }
    let Ok(src) = ThemeSource::open(&path, &job.props) else {
        return;
    };
    let mut src = src.with_demo();
    // Mirror and filter of the library as on the tile image.
    let look = job.item.as_ref().map(|i| de_ui::anim::look_of(i).0);
    let started = Instant::now();
    while alive() && started.elapsed() < MAX_RUN {
        let t = Instant::now();
        let Ok(frame) = src.next_frame() else { return };
        let mut img = shrink(&frame.image);
        if let Some(look) = &look {
            img = look.source(&img).into_owned();
            look.filter_in_place(&mut img);
        }
        if let Some(f) = job.color {
            f.apply(&mut img);
        }
        let buf = SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height());
        let k = key.clone();
        post(move |a| a.hover_frame(run_id, k, buf));
        std::thread::sleep(frame.delay.max(MIN_FRAME).saturating_sub(t.elapsed()));
    }
}

pub(super) fn wire(w: &AppWindow) {
    w.global::<crate::Vw>().on_hover(|key, on| {
        with_app(|a| a.tile_hover(key.to_string(), on));
    });
}
