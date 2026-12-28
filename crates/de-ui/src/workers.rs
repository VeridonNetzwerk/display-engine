// SPDX-License-Identifier: GPL-3.0-or-later
//! Background threads: compute preview/image and tile thumbnails.

use de_core::library::{Item, Kind};
use de_devices::catalog::Model;
use de_render::Placement;
use de_render::preview::preview_image;
use de_ui::anim::{Layers, MediaAnimation, Source};
use de_ui::engine::Animation;
use de_ui::media::{self, LoadError};
use image::RgbaImage;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct RenderJob {
    pub seq: u64,
    /// Library entry (copy at the time of the request).
    pub entry: Item,
    pub model: Model,
    pub placement: Placement,
    pub brightness: u8,
    /// Display color balance (preview only; the engine applies it when sending).
    pub color: Option<de_render::ColorFix>,
    /// Send the finished image additionally to this display.
    pub send_to: Option<String>,
}

pub enum RenderDone {
    Ok {
        seq: u64,
        item: u64,
        preview: SharedPixelBuffer<Rgba8Pixel>,
        frame: Option<RgbaImage>,
        /// Instead of `frame` for GIF, video and slideshow.
        play: Option<Box<dyn Animation>>,
        send_to: Option<String>,
    },
    Failed {
        item: u64,
        path: PathBuf,
        /// The foreground is missing, not the entry itself.
        foreground: bool,
        error: LoadError,
    },
}

pub fn to_buffer(img: &RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height())
}

/// Starts the render thread. Older, still waiting requests are skipped; a send request is not lost
/// in the process.
pub fn spawn_render(done: impl Fn(RenderDone) + Send + 'static) -> Sender<RenderJob> {
    let (tx, rx): (Sender<RenderJob>, Receiver<RenderJob>) = channel();
    std::thread::Builder::new()
        .name("render".into())
        .spawn(move || {
            let mut cache = Cache::default();
            // Is there currently a source image in the cache?
            let mut cached = false;
            loop {
                // After 5 s without a request, release the cached source image; afterwards wait
                // without a time limit (no waking while idle).
                let next = if cached {
                    rx.recv_timeout(std::time::Duration::from_secs(5))
                } else {
                    rx.recv()
                        .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected)
                };
                let first = match next {
                    Ok(j) => j,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        cache = Cache::default();
                        cached = false;
                        continue;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                };
                cached = true;
                // Fetch all waiting requests: send requests are all completed, of pure previews
                // only the newest one.
                let mut pending = vec![first];
                pending.extend(rx.try_iter());
                let last_preview = pending.iter().rposition(|j| j.send_to.is_none());
                let jobs: Vec<RenderJob> = pending
                    .into_iter()
                    .enumerate()
                    .filter(|(i, j)| j.send_to.is_some() || Some(*i) == last_preview)
                    .map(|(_, j)| j)
                    .collect();
                for job in jobs {
                    render_one(&mut cache, job, &done);
                }
            }
        })
        .expect("Render-Thread");
    tx
}

/// Last used source and foreground, so that sliders stay smooth.
#[derive(Default)]
struct Cache {
    src: Option<(SourceKey, Arc<RgbaImage>)>,
    fg: Option<(PathBuf, Arc<RgbaImage>)>,
}

type SourceKey = (Kind, PathBuf, Option<String>, (u32, u32));

fn render_one(cache: &mut Cache, job: RenderJob, done: &impl Fn(RenderDone)) {
    let e = &job.entry;
    let m = &job.model;
    let size = Layers::new(m.clone(), job.placement, None).content_size();
    // Web pages depend on the page size, everything else only on the source. Windows change
    // constantly and are re-screenshotted every time.
    let key: SourceKey = (
        e.kind,
        e.path.clone(),
        e.address.clone(),
        if e.kind == Kind::Web || e.is_docked() {
            size
        } else {
            (0, 0)
        },
    );
    let src = match &cache.src {
        // Windows and themes change continuously and are fetched anew every time.
        Some((k, img)) if *k == key && !matches!(e.kind, Kind::Window | Kind::Theme) => {
            Ok(img.clone())
        }
        _ => media::load_first(e, size).map(Arc::new),
    };
    let src = match src {
        Ok(s) => {
            cache.src = Some((key, s.clone()));
            s
        }
        Err(error) => {
            done(RenderDone::Failed {
                item: e.id,
                path: failed_path(e),
                foreground: false,
                error,
            });
            return;
        }
    };
    let fg = match &e.foreground {
        None => None,
        Some(p) => match &cache.fg {
            Some((cp, img)) if cp == p => Some(img.clone()),
            _ => match media::load_image(p) {
                Ok(img) => {
                    let img = Arc::new(img);
                    cache.fg = Some((p.clone(), img.clone()));
                    Some(img)
                }
                Err(error) => {
                    done(RenderDone::Failed {
                        item: e.id,
                        path: p.clone(),
                        foreground: true,
                        error,
                    });
                    return;
                }
            },
        },
    };
    // The content determines the orientation: a landscape theme or video runs landscape, a portrait
    // one portrait. Web pages are drawn at the size of the display (landscape).
    let mut placement = job.placement;
    if e.is_docked() {
        // The window has the size of the display; show other sizes (minimum size) in full.
        placement.fit = de_render::Fit::Contain;
    } else if e.kind != Kind::Web {
        placement.rotation = de_render::rotation_for(m.framebuffer, Some(src.dimensions()));
    }
    let (look, speed) = de_ui::anim::look_of(e);
    let layers = Layers::new(m.clone(), placement, fg.as_deref()).with_look(look, speed);
    let frame = layers.frame(&src);
    let pv = preview_image(
        m,
        &frame,
        placement.rotation,
        job.brightness,
        job.color.as_ref(),
    );
    let (frame, play): (Option<RgbaImage>, Option<Box<dyn Animation>>) = match &job.send_to {
        None => (None, None),
        Some(_) => match Source::for_item(e, size) {
            None => (Some(frame), None),
            Some(source) => (None, Some(Box::new(MediaAnimation::new(source, layers)))),
        },
    };
    done(RenderDone::Ok {
        seq: job.seq,
        item: e.id,
        preview: to_buffer(&pv),
        frame,
        play,
        send_to: job.send_to,
    });
}

/// What is called "file" in the error message.
fn failed_path(e: &Item) -> PathBuf {
    match &e.address {
        Some(a) => PathBuf::from(a),
        None => e.path.clone(),
    }
}

pub struct ThumbDone {
    pub item: u64,
    pub result: Result<(SharedPixelBuffer<Rgba8Pixel>, (u32, u32)), LoadError>,
}

/// For which display a tile image is computed.
#[derive(Clone)]
pub struct View {
    pub color: Option<de_render::ColorFix>,
}

/// Request for a tile image. With `view` it shows exactly what this display would show.
pub struct ThumbJob {
    pub item: Item,
    pub view: Option<View>,
}

pub fn spawn_thumbs(done: impl Fn(ThumbDone) + Send + 'static) -> Sender<ThumbJob> {
    let (tx, rx) = channel::<ThumbJob>();
    std::thread::Builder::new()
        .name("thumbs".into())
        .spawn(move || {
            while let Ok(first) = rx.recv() {
                // Merge waiting requests: only the newest one per entry.
                let mut jobs = vec![first];
                jobs.extend(rx.try_iter());
                let mut seen = std::collections::HashSet::new();
                let jobs: Vec<ThumbJob> = jobs
                    .into_iter()
                    .rev()
                    .filter(|j| seen.insert(j.item.id))
                    .collect();
                for job in jobs.into_iter().rev() {
                    let item = job.item.id;
                    let result = match &job.view {
                        Some(v) if !matches!(job.item.kind, Kind::Web | Kind::Window) => {
                            view_thumb(&job.item, v)
                        }
                        _ => media::thumbnail(&job.item, 360),
                    }
                    .map(|(t, dims)| (to_buffer(&t), dims));
                    done(ThumbDone { item, result });
                }
            }
        })
        .expect("Thumbnail-Thread");
    tx
}

/// Tile image the way the theme would look on a display at a suitable size: in its own aspect
/// ratio, without the black borders of the currently selected display. Mirroring, filter and
/// display color balance still apply. Plus the original size of the source.
fn view_thumb(e: &Item, v: &View) -> Result<(RgbaImage, (u32, u32)), LoadError> {
    let (img, dims) = media::thumbnail(e, 360)?;
    let (look, _) = de_ui::anim::look_of(e);
    let mut img = look.source(&img).into_owned();
    look.filter_in_place(&mut img);
    if let Some(f) = v.color.filter(|f| !f.is_identity()) {
        f.apply(&mut img);
    }
    Ok((img, dims))
}
