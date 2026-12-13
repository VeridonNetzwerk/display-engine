// SPDX-License-Identifier: GPL-3.0-or-later
//! Hintergrund-Threads: Vorschau/Bild berechnen und Vorschaubilder für Kacheln.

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
    /// Bibliothekseintrag (Kopie zum Zeitpunkt des Auftrags).
    pub entry: Item,
    pub model: Model,
    pub placement: Placement,
    pub brightness: u8,
    /// Farbausgleich des Displays (nur für die Vorschau; die Engine wendet ihn beim Senden an).
    pub color: Option<de_render::ColorFix>,
    /// Fertiges Bild zusätzlich an dieses Display schicken.
    pub send_to: Option<String>,
}

pub enum RenderDone {
    Ok {
        seq: u64,
        item: u64,
        preview: SharedPixelBuffer<Rgba8Pixel>,
        frame: Option<RgbaImage>,
        /// Statt `frame` bei GIF, Video und Diashow.
        play: Option<Box<dyn Animation>>,
        send_to: Option<String>,
    },
    Failed {
        item: u64,
        path: PathBuf,
        /// Der Vordergrund fehlt, nicht der Eintrag selbst.
        foreground: bool,
        error: LoadError,
    },
}

pub fn to_buffer(img: &RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height())
}

/// Startet den Render-Thread. Ältere, noch wartende Aufträge werden übersprungen;
/// ein Sendewunsch geht dabei nicht verloren.
pub fn spawn_render(done: impl Fn(RenderDone) + Send + 'static) -> Sender<RenderJob> {
    let (tx, rx): (Sender<RenderJob>, Receiver<RenderJob>) = channel();
    std::thread::Builder::new()
        .name("render".into())
        .spawn(move || {
            let mut cache = Cache::default();
            // Liegt gerade ein Quellbild im Zwischenspeicher?
            let mut cached = false;
            loop {
                // Nach 5 s ohne Auftrag das zwischengespeicherte Quellbild freigeben; danach
                // ohne Zeitgrenze warten (kein Aufwachen im Leerlauf).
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
                // Alle wartenden Aufträge holen: Sendeaufträge werden alle erledigt,
                // von reinen Vorschauen nur die neueste.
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

/// Zuletzt benutzte Quelle und Vordergrund, damit Regler flüssig bleiben.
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
    // Webseiten hängen von der Seitengröße ab, alles andere nur von der Quelle.
    // Fenster ändern sich ständig und werden jedes Mal neu abfotografiert.
    let key: SourceKey = (
        e.kind,
        e.path.clone(),
        e.address.clone(),
        if e.kind == Kind::Web { size } else { (0, 0) },
    );
    let src = match &cache.src {
        // Fenster und Themes ändern sich laufend und werden jedes Mal neu geholt.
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
    // Der Inhalt bestimmt die Ausrichtung: Ein quer angelegtes Theme oder Video läuft quer,
    // ein hochkantes hochkant. Webseiten werden in der Größe des Displays (quer) gezeichnet.
    let mut placement = job.placement;
    if e.kind != Kind::Web {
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

/// Was im Fehlerhinweis als „Datei“ genannt wird.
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

/// Für welches Display ein Kachelbild gerechnet wird.
#[derive(Clone)]
pub struct View {
    pub model: Model,
    pub placement: Placement,
    pub color: Option<de_render::ColorFix>,
}

/// Auftrag für ein Kachelbild. Mit `view` zeigt es genau das, was dieses Display zeigen würde.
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
                // Wartende Aufträge zusammenfassen: je Eintrag nur der neueste.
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

/// Kachelbild wie am Display: gleicher Weg wie die große Vorschau (Platzierung, Stauchen,
/// Darstellung, Vordergrund, Farbausgleich), nur kleiner. Dazu die Originalgröße der Quelle.
fn view_thumb(e: &Item, v: &View) -> Result<(RgbaImage, (u32, u32)), LoadError> {
    let m = &v.model;
    let size = Layers::new(m.clone(), v.placement, None).content_size();
    let src = media::load_still(e, size)?;
    let dims = src.dimensions();
    let mut placement = v.placement;
    placement.rotation = de_render::rotation_for(m.framebuffer, Some(dims));
    let fg = e
        .foreground
        .as_ref()
        .and_then(|p| media::load_image(p).ok());
    let (look, speed) = de_ui::anim::look_of(e);
    let frame = Layers::new(m.clone(), placement, fg.as_ref())
        .with_look(look, speed)
        .frame(&src);
    let img = preview_image(m, &frame, placement.rotation, 100, v.color.as_ref());
    let (tw, th) = media::thumb_size(img.width(), img.height(), 360);
    Ok((image::imageops::thumbnail(&img, tw, th), dims))
}
