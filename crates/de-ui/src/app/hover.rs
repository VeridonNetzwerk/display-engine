// SPDX-License-Identifier: GPL-3.0-or-later
//! Kachel unter der Maus (Bibliothek und „Entdecken“): Das Theme läuft sofort mit
//! Beispielwerten, die hin und her gehen, statt als Standbild. Nur Themes; Bilder, GIFs und Videos bleiben, wie
//! sie sind. Nicht installierte Themes aus „Entdecken“ werden dafür wie bei der Live-Vorschau in
//! den Zwischenordner geladen (mit Prüfsumme). Es läuft immer nur eine Kachel.

use super::*;
use de_core::library::Kind;
use de_media::FrameSource;
use de_ui::theme_src::ThemeSource;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Jede Kachel bekommt eine Nummer; ältere Fäden hören auf, sobald sie sich ändert.
static HOVER_GEN: AtomicU64 = AtomicU64::new(0);
/// Höchstens so viele Bilder pro Sekunde.
const MIN_FRAME: Duration = Duration::from_millis(100);
/// Sicherheitsgrenze, falls das Verlassen der Kachel nicht ankommt.
const MAX_RUN: Duration = Duration::from_secs(600);

/// Was zur Kachel gehört: Datei (oder Eintrag zum Laden), Eigenschaften, Aussehen.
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
    /// Kachel, für die gerade Bilder entstehen („lib:<id>“, „dc:<id>“).
    key: String,
}

impl App {
    /// Maus kommt auf eine Kachel (`on`) oder verlässt sie.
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
        // Fenster versteckt oder anderer Reiter (die Kachel meldet das Verlassen dann nicht).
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

/// Bild verkleinern wie die Kachelbilder der Bibliothek: nach der kurzen Seite. Nach der langen
/// bliebe von einem breiten Theme zu wenig Höhe, und die Kachel würde sie grob hochziehen.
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
    // Spiegeln und Filter der Bibliothek wie auf dem Kachelbild.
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
