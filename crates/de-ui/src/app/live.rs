// SPDX-License-Identifier: GPL-3.0-or-later
//! Vorschau in „Entdecken“: Das gewählte Theme läuft im Detailbereich mit Beispielwerten, die
//! hin und her gehen. Startet beim Auswählen eines Themes von selbst. Nicht installierte Themes
//! werden dafür in einen Zwischenordner geladen (geprüft wie beim Installieren), nicht in die
//! Bibliothek. Echte Messwerte zeigt nur das Display selbst.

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
    /// Vorschau für ein Theme starten.
    fn live_start(&mut self, id: String) {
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
        }
        std::thread::spawn(move || {
            let path = match local {
                Some(p) => p,
                None => match download(&e) {
                    Ok(p) => p,
                    Err(_) => {
                        post(move |a| a.live_failed(run_id));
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
        }
    }

    /// Theme ausgewählt: Vorschau starten, wenn sie nicht schon dafür läuft.
    pub(super) fn live_auto(&mut self, id: &str) {
        // Nach einem Fehler (Zustand 3) startet erneutes Auswählen neu.
        let running = self.window.as_ref().is_some_and(|w| {
            let g = w.global::<Dc>();
            g.get_live_id() == id && g.get_live_state() != 3
        });
        if !running && !id.is_empty() {
            self.live_start(id.to_string());
        }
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

    /// Fehler: Das Standbild bleibt, erneutes Auswählen versucht es wieder.
    fn live_failed(&mut self, run_id: u64) {
        if run_id != LIVE_GEN.load(Ordering::SeqCst) {
            return;
        }
        LIVE_GEN.fetch_add(1, Ordering::SeqCst);
        if let Some(w) = &self.window {
            w.global::<Dc>().set_live_state(3);
        }
    }
}

/// Theme-Datei in den Zwischenordner laden und wie beim Installieren prüfen.
pub(super) fn download(e: &store::Entry) -> Result<PathBuf, String> {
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
    let Ok(src) = ThemeSource::open(&path, &Default::default()) else {
        post(move |a| a.live_failed(run_id));
        return;
    };
    let mut src = src.with_demo();
    let started = Instant::now();
    while LIVE_GEN.load(Ordering::SeqCst) == run_id && started.elapsed() < MAX_RUN {
        let t = Instant::now();
        let Ok(frame) = src.next_frame() else {
            post(move |a| a.live_failed(run_id));
            return;
        };
        let buf = to_buffer(&frame.image);
        post(move |a| a.live_frame(run_id, buf));
        let wait = frame.delay.max(MIN_FRAME).saturating_sub(t.elapsed());
        std::thread::sleep(wait);
    }
    if LIVE_GEN.load(Ordering::SeqCst) == run_id {
        post(|a| a.live_stop());
    }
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
