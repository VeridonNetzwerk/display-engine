// SPDX-License-Identifier: GPL-3.0-or-later
//! Layers (content + foreground) and animations from GIF, video and slideshow.

use crate::engine::Animation;
use de_core::library::{CursorEdge, Item, Kind};
use de_devices::catalog::Model;
use de_media::FrameSource;
use de_media::cursor::Edge;
use de_render::{
    ImageFilter, Look, Placement, blend_over, compose, compose_layer, visible_in_design,
};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Sets a source image and places the foreground on top of it.
pub struct Layers {
    model: Model,
    placement: Placement,
    /// Already in image-memory size and orientation.
    foreground: Option<RgbaImage>,
    look: Look,
    /// Playback speed, 1.0 = normal.
    speed: f32,
}

/// Appearance and speed from a library entry.
pub fn look_of(item: &Item) -> (Look, f32) {
    use de_core::library::Filter as F;
    let filter = match item.filter {
        F::None => ImageFilter::None,
        F::Gray => ImageFilter::Gray,
        F::Sepia => ImageFilter::Sepia,
        F::Invert => ImageFilter::Invert,
        F::Warm => ImageFilter::Warm,
        F::Cool => ImageFilter::Cool,
        F::Vivid => ImageFilter::Vivid,
        F::Faded => ImageFilter::Faded,
    };
    let speed = if matches!(item.kind, Kind::Gif | Kind::Video) {
        item.speed.clamp(25, 400) as f32 / 100.0
    } else {
        1.0
    };
    (
        Look {
            mirror_h: item.mirror_h,
            mirror_v: item.mirror_v,
            filter,
        },
        speed,
    )
}

impl Layers {
    pub fn new(model: Model, placement: Placement, foreground: Option<&RgbaImage>) -> Self {
        let foreground = foreground
            .map(|fg| compose_layer(fg, model.framebuffer, model.visible, placement.rotation));
        Self {
            model,
            placement,
            foreground,
            look: Look::default(),
            speed: 1.0,
        }
    }

    /// Set mirroring, filters and speed.
    pub fn with_look(mut self, look: Look, speed: f32) -> Self {
        self.look = look;
        self.speed = if speed > 0.0 { speed } else { 1.0 };
        self
    }

    /// Display time of an image at the set speed.
    pub fn delay(&self, d: Duration) -> Duration {
        if self.speed == 1.0 {
            d
        } else {
            d.div_f32(self.speed)
        }
    }

    /// Size of the visible area in design orientation (for websites).
    pub fn content_size(&self) -> (u32, u32) {
        let v = visible_in_design(
            self.model.visible,
            self.model.framebuffer,
            self.placement.rotation,
        );
        (v.width, v.height)
    }

    /// Finished, opaque image in image-memory size.
    pub fn frame(&self, src: &RgbaImage) -> RgbaImage {
        let src = self.look.source(src);
        let mut f = compose(
            &src,
            self.model.framebuffer,
            self.model.visible,
            &self.placement,
        );
        self.look.filter_in_place(&mut f);
        if let Some(fg) = &self.foreground {
            blend_over(&mut f, fg);
        }
        f
    }
}

pub enum Source {
    /// GIF or video.
    File(PathBuf),
    Slideshow {
        dir: PathBuf,
        interval: Duration,
    },
    Web {
        url: String,
        size: (u32, u32),
        interval: Duration,
    },
    /// `programm.exe|Title`
    Window {
        spec: String,
        interval: Duration,
    },
    /// Window placed fixed on the display at its size, operable with the mouse.
    Dock {
        spec: String,
        size: (u32, u32),
        interval: Duration,
        launch: Option<String>,
        edge: Option<Edge>,
    },
    /// `.detheme` with live values and values of its own properties.
    Theme(PathBuf, std::collections::BTreeMap<String, String>),
    /// Theme from the editor, live.
    Editor(Arc<crate::theme_src::Feed>),
}

impl Source {
    /// Source for an animated entry; `None` for still images. `size` is the page size for websites.
    pub fn for_item(item: &Item, size: (u32, u32)) -> Option<Source> {
        let per_frame = Duration::from_millis(1000 / item.rate.clamp(1, 30) as u64);
        Some(match item.kind {
            Kind::Image => return None,
            Kind::Gif | Kind::Video => Source::File(item.path.clone()),
            Kind::Slideshow => Source::Slideshow {
                dir: item.path.clone(),
                interval: Duration::from_secs(item.interval.max(1) as u64),
            },
            Kind::Web => Source::Web {
                url: item.address.clone()?,
                size,
                interval: per_frame,
            },
            Kind::Window if item.pinned => Source::Dock {
                spec: item.address.clone()?,
                size,
                interval: per_frame,
                launch: item.launch.clone(),
                edge: match item.edge {
                    CursorEdge::Bottom => Some(Edge::Bottom),
                    CursorEdge::Top => Some(Edge::Top),
                    CursorEdge::Left => Some(Edge::Left),
                    CursorEdge::Right => Some(Edge::Right),
                    CursorEdge::Off => None,
                },
            },
            Kind::Window => Source::Window {
                spec: item.address.clone()?,
                interval: per_frame,
            },
            Kind::Theme => Source::Theme(item.path.clone(), item.props.clone()),
        })
    }
}

type Produced = Result<(RgbaImage, Duration), String>;

/// Decodes and sets images in a separate thread ahead of time, up to two images in advance. This
/// way decoding and sending (JPEG + USB in the engine thread) run concurrently. If the animation is
/// discarded, the thread ends on its own at the next image.
pub struct MediaAnimation {
    start: Option<(Source, Layers)>,
    rx: Option<std::sync::mpsc::Receiver<Produced>>,
    /// Set by the producer thread: the theme listens to the tone.
    live: Arc<AtomicBool>,
    /// With `live`, each `next` requests its image only now, so that it shows the tone of the
    /// moment.
    ask: Option<std::sync::mpsc::Sender<()>>,
}

impl MediaAnimation {
    pub fn new(source: Source, layers: Layers) -> Self {
        Self {
            start: Some((source, layers)),
            rx: None,
            live: Arc::default(),
            ask: None,
        }
    }

    fn spawn(
        source: Source,
        layers: Layers,
        live: Arc<AtomicBool>,
    ) -> Result<
        (
            std::sync::mpsc::Receiver<Produced>,
            std::sync::mpsc::Sender<()>,
        ),
        String,
    > {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Produced>(2);
        let (ask, asked) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("media".into())
            .spawn(move || {
                let opened: Result<Box<dyn FrameSource>, String> = match &source {
                    Source::File(p) => de_media::open(p).map_err(|e| e.to_string()),
                    Source::Slideshow { dir, interval } => {
                        de_media::slideshow::Slideshow::open(dir, *interval)
                            .map(|s| Box::new(s) as Box<dyn FrameSource>)
                            .map_err(|e| e.to_string())
                    }
                    Source::Web {
                        url,
                        size,
                        interval,
                    } => de_media::web::WebSource::open(url, *size, *interval)
                        .map(|s| Box::new(s) as Box<dyn FrameSource>)
                        .map_err(|e| e.to_string()),
                    Source::Window { spec, interval } => {
                        Ok(Box::new(de_media::window::WindowSource::new(
                            de_media::window::WindowMatch::parse(spec),
                            *interval,
                        )) as Box<dyn FrameSource>)
                    }
                    Source::Dock {
                        spec,
                        size,
                        interval,
                        launch,
                        edge,
                    } => Ok(Box::new(de_media::dock::DockSource::new(
                        de_media::window::WindowMatch::parse(spec),
                        *size,
                        *interval,
                        launch.clone(),
                        *edge,
                    )) as Box<dyn FrameSource>),
                    Source::Theme(p, props) => crate::theme_src::ThemeSource::open(p, props)
                        .map(|s| {
                            live.store(s.has_visualizer(), Ordering::Release);
                            Box::new(s.with_audio()) as Box<dyn FrameSource>
                        })
                        .map_err(|e| e.to_string()),
                    Source::Editor(feed) => {
                        // Render nothing in advance: changes should appear immediately.
                        live.store(true, Ordering::Release);
                        Ok(Box::new(crate::theme_src::FeedSource::new(feed.clone()))
                            as Box<dyn FrameSource>)
                    }
                };
                let mut src = match opened {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
                let mut first = true;
                loop {
                    // Equalizer: only one image in advance, otherwise it lags behind the tone.
                    if !first && live.load(Ordering::Acquire) && asked.recv().is_err() {
                        return;
                    }
                    first = false;
                    let item = src
                        .next_frame()
                        .map(|f| (layers.frame(&f.image), layers.delay(f.delay)))
                        .map_err(|e| e.to_string());
                    let stop = item.is_err();
                    if tx.send(item).is_err() || stop {
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok((rx, ask))
    }
}

impl Animation for MediaAnimation {
    fn live(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    fn next(&mut self) -> Result<(RgbaImage, Duration), String> {
        if let Some((source, layers)) = self.start.take() {
            let (rx, ask) = Self::spawn(source, layers, self.live.clone())?;
            self.rx = Some(rx);
            self.ask = Some(ask);
        }
        let item = match &self.rx {
            Some(rx) => rx.recv().map_err(|_| "Wiedergabe beendet".to_string())?,
            None => Err("Wiedergabe beendet".into()),
        };
        // Equalizer: order the next image now; it is created while this one is being decoded and
        // sent. Without that, drawing and sending share one image period.
        if self.live()
            && let Some(ask) = &self.ask
        {
            let _ = ask.send(());
        }
        item
    }
}
