// SPDX-License-Identifier: GPL-3.0-or-later
//! Live-Vorschau in „Entdecken“: Das gewählte Theme läuft im Detailbereich mit den echten
//! Messwerten dieses PCs (CPU, Grafikkarte, Uhrzeit …) statt als vorher aufgenommenes GIF.
//! Startet beim Auswählen eines Themes von selbst (Knopf zum Anhalten). Nicht installierte
//! Themes werden dafür in einen Zwischenordner geladen (geprüft wie beim Installieren), nicht
//! in die Bibliothek. Fehler und Messwerte ohne Wert auf diesem PC stehen unter dem Bild.

use super::*;
use crate::Dc;
use de_media::FrameSource;
use de_ui::store;
use de_ui::theme_src::ThemeSource;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Jede gestartete Vorschau bekommt eine Nummer; ältere Fäden hören auf, sobald sie sich ändert.
static LIVE_GEN: AtomicU64 = AtomicU64::new(0);
/// Höchstens so viele Bilder pro Sekunde (Vorschau, nicht das Display).
const MIN_FRAME: Duration = Duration::from_millis(100);
/// Breite der Vorschau in Pixeln (lange Seite).
const MAX_SIDE: u32 = 640;
/// Nach so langer Zeit hört die Vorschau von selbst auf.
const MAX_RUN: Duration = Duration::from_secs(600);

/// Zwischenordner für Themes, die nur angesehen werden.
fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("DisplayEngine-Live")
}

/// Bild verkleinern (lange Seite höchstens `MAX_SIDE`) und für Slint umwandeln.
fn to_buffer(img: &image::RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = img.dimensions();
    let scale = (MAX_SIDE as f32 / w.max(h).max(1) as f32).min(1.0);
    let small;
    let img = if scale < 1.0 {
        small = image::imageops::resize(
            img,
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
        &small
    } else {
        img
    };
    SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height())
}

impl App {
    /// Knopf „Live-Vorschau“: starten oder (läuft schon für dieses Theme) beenden.
    pub(super) fn live_toggle(&mut self, id: String) {
        // Nach einem Fehler startet der Knopf neu, statt nur aufzuräumen.
        let running = self.window.as_ref().is_some_and(|w| {
            let g = w.global::<Dc>();
            g.get_live_id() == id.as_str() && g.get_live_state() != 3
        });
        if running {
            self.live_stop();
            return;
        }
        self.live_stop();
        let Some(e) = self.discover_entry(&id) else {
            return;
        };
        let local = self.discover_installed_path(&id);
        let run_id = LIVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(w) = &self.window {
            let g = w.global::<Dc>();
            g.set_live_id(id.clone().into());
            g.set_live_state(1);
            g.set_live_issues(Default::default());
            g.set_live_checked(false);
        }
        std::thread::spawn(move || {
            let path = match local {
                Some(p) => p,
                None => match download(&e) {
                    Ok(p) => p,
                    Err(err) => {
                        post(move |a| a.live_failed(run_id, err));
                        return;
                    }
                },
            };
            run(run_id, path);
        });
    }

    pub(super) fn live_stop(&mut self) {
        LIVE_GEN.fetch_add(1, Ordering::SeqCst);
        if let Some(w) = &self.window {
            let g = w.global::<Dc>();
            g.set_live_id("".into());
            g.set_live_state(0);
            g.set_live_issues(Default::default());
            g.set_live_checked(false);
        }
    }

    /// Theme ausgewählt: Live-Vorschau starten, wenn sie nicht schon dafür läuft.
    pub(super) fn live_auto(&mut self, id: &str) {
        let running = self
            .window
            .as_ref()
            .is_some_and(|w| w.global::<Dc>().get_live_id() == id);
        if !running && !id.is_empty() {
            self.live_toggle(id.to_string());
        }
    }

    /// Hinweise nach der ersten Messung (Messwerte ohne Wert auf diesem PC).
    fn live_checked(&mut self, run_id: u64, missing: Vec<String>) {
        if run_id != LIVE_GEN.load(Ordering::SeqCst) {
            return;
        }
        let Some(w) = &self.window else { return };
        let german = de_ui::i18n::current() == de_ui::i18n::Lang::De;
        let names: Vec<slint::SharedString> = missing
            .iter()
            .map(|id| {
                let (de, en) = de_sensors::labels(id);
                tf("dc.live.missing", &[("0", if german { &de } else { &en })]).into()
            })
            .collect();
        let g = w.global::<Dc>();
        g.set_live_issues(slint::ModelRc::new(slint::VecModel::from(names)));
        g.set_live_checked(true);
    }

    fn live_frame(&mut self, run_id: u64, buf: SharedPixelBuffer<Rgba8Pixel>) {
        if run_id != LIVE_GEN.load(Ordering::SeqCst) {
            return;
        }
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        // Anderer Reiter oder Fenster versteckt: aufhören, statt im Hintergrund zu rechnen.
        if w.get_tab() != 1 || !w.window().is_visible() {
            self.live_stop();
            return;
        }
        let g = w.global::<Dc>();
        g.set_live_frame(slint::Image::from_rgba8(buf));
        g.set_live_state(2);
    }

    /// Fehler bleibt unter dem Bild stehen (Zustand 3), statt nur kurz als Meldung.
    fn live_failed(&mut self, run_id: u64, err: String) {
        if run_id != LIVE_GEN.load(Ordering::SeqCst) {
            return;
        }
        LIVE_GEN.fetch_add(1, Ordering::SeqCst);
        if let Some(w) = &self.window {
            let g = w.global::<Dc>();
            g.set_live_state(3);
            g.set_live_checked(true);
            let msg: slint::SharedString = err.into();
            g.set_live_issues(slint::ModelRc::new(slint::VecModel::from(vec![msg])));
        }
    }
}

/// Theme-Datei in den Zwischenordner laden und wie beim Installieren prüfen.
fn download(e: &store::Entry) -> Result<PathBuf, String> {
    let dir = cache_dir();
    let fin = dir.join(format!("{}.detheme", e.id));
    if let Ok(bytes) = std::fs::read(&fin)
        && store::sha256(&bytes).as_deref() == Some(e.sha256.to_ascii_lowercase().as_str())
    {
        return Ok(fin);
    }
    let bytes = store::get(&store::url_of(&e.file), store::MAX_THEME)?;
    if store::sha256(&bytes).as_deref() != Some(e.sha256.to_ascii_lowercase().as_str()) {
        return Err("Prüfsumme stimmt nicht".into());
    }
    std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
    std::fs::write(&fin, &bytes).map_err(|x| x.to_string())?;
    de_theme::Package::load(&fin).map_err(|x| {
        let _ = std::fs::remove_file(&fin);
        x.to_string()
    })?;
    Ok(fin)
}

/// Bilder erzeugen, bis eine neue Vorschau startet oder die Zeit um ist.
fn run(run_id: u64, path: PathBuf) {
    let mut src = match ThemeSource::open(&path, &Default::default()) {
        Ok(s) => s,
        Err(e) => {
            let msg = e.to_string();
            post(move |a| a.live_failed(run_id, msg));
            return;
        }
    };
    let started = Instant::now();
    let mut checked = false;
    while LIVE_GEN.load(Ordering::SeqCst) == run_id && started.elapsed() < MAX_RUN {
        let t = Instant::now();
        let frame = match src.next_frame() {
            Ok(f) => f,
            Err(e) => {
                let msg = e.to_string();
                post(move |a| a.live_failed(run_id, msg));
                return;
            }
        };
        let buf = to_buffer(&frame.image);
        post(move |a| a.live_frame(run_id, buf));
        if !checked {
            checked = true;
            let missing = src.missing_sensors();
            post(move |a| a.live_checked(run_id, missing));
        }
        let wait = frame.delay.max(MIN_FRAME).saturating_sub(t.elapsed());
        std::thread::sleep(wait);
    }
    if LIVE_GEN.load(Ordering::SeqCst) == run_id {
        post(|a| a.live_stop());
    }
}

pub(super) fn wire(w: &AppWindow) {
    w.global::<Dc>().on_live_toggle(|id| {
        with_app(|a| a.live_toggle(id.to_string()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_is_scaled_down() {
        let img = image::RgbaImage::new(1920, 480);
        let b = to_buffer(&img);
        assert_eq!((b.width(), b.height()), (640, 160));
        let small = to_buffer(&image::RgbaImage::new(320, 240));
        assert_eq!((small.width(), small.height()), (320, 240));
    }
}
