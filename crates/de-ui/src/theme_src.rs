// SPDX-License-Identifier: GPL-3.0-or-later
//! Ein `.detheme` als Bildquelle: liest die Sensoren, die das Theme braucht, und zeichnet es
//! im Takt des Themes neu. Animierte Themes zeichnen öfter, lesen die Sensoren aber weiter
//! nur im Takt des Themes.

use de_media::{Frame, FrameSource, MediaError};
use de_theme::{Package, Renderer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Ein Sensor-Leser für das ganze Programm. Die erste Messung öffnet die Quellen (Windows-
/// Leistungsindikatoren, Grafikkarte) und dauert eine halbe Sekunde; danach sind es wenige
/// Millisekunden. Vorschau, Kacheln und Displays teilen ihn sich deshalb.
fn hub() -> &'static Mutex<de_sensors::Hub> {
    static HUB: OnceLock<Mutex<de_sensors::Hub>> = OnceLock::new();
    HUB.get_or_init(|| Mutex::new(de_sensors::Hub::new()))
}

/// Liest `ids` mit dem gemeinsamen Leser. Beim ersten Mal für einen Sensor zweimal mit kurzem
/// Abstand, damit Raten (Last, Netz) gleich einen Wert haben.
fn read_shared(ids: &[String]) -> de_sensors::Readings {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    let new = seen
        .lock()
        .map(|s| ids.iter().any(|i| !s.contains(i)))
        .unwrap_or(true);
    let read = || hub().lock().map(|mut h| h.read(ids)).unwrap_or_default();
    if new && !ids.is_empty() {
        let _ = read();
        std::thread::sleep(Duration::from_millis(200));
        if let Ok(mut s) = seen.lock() {
            s.extend(ids.iter().cloned());
        }
    }
    read()
}

pub struct ThemeSource {
    renderer: Renderer,
    ids: Vec<String>,
    started: Option<Instant>,
    last_read: Option<Instant>,
    values: de_sensors::Readings,
    videos: crate::theme_video::VideoLayers,
    /// Ton des Themes (nur auf einem Display, nicht für Vorschaubilder).
    audio: Option<de_media::audio::AudioPlayer>,
}

impl ThemeSource {
    /// `props`: Werte eigener Eigenschaften aus der Bibliothek.
    pub fn open(path: &Path, props: &BTreeMap<String, String>) -> Result<Self, MediaError> {
        let pkg = Package::load(path).map_err(|e| match e {
            de_theme::ThemeError::Missing => MediaError::Missing(path.to_path_buf()),
            other => MediaError::Unreadable(other.to_string()),
        })?;
        let german = crate::i18n::current() == crate::i18n::Lang::De;
        let mut renderer = Renderer::new(pkg, german);
        renderer.set_prop_values(
            props
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<HashMap<_, _>>(),
        );
        let ids = renderer.sensors();
        let videos = crate::theme_video::VideoLayers::open(&renderer);
        Ok(Self {
            renderer,
            ids,
            started: None,
            last_read: None,
            values: de_sensors::Readings::new(),
            videos,
            audio: None,
        })
    }

    /// Sensoren, die das Theme braucht und die bei der letzten Messung keinen Wert hatten
    /// (gibt es auf diesem PC nicht oder gerade nicht, z. B. FPS ohne laufendes Spiel).
    pub fn missing_sensors(&self) -> Vec<String> {
        self.ids
            .iter()
            .filter(|i| !self.values.contains_key(*i))
            .cloned()
            .collect()
    }

    /// Hat das Theme Balken, die zum Ton ausschlagen?
    pub fn has_visualizer(&self) -> bool {
        let layers = &self.renderer.package().theme.layers;
        layers
            .iter()
            .any(|l| matches!(&**l, de_theme::model::Layer::Visualizer { .. }))
    }

    /// Ton des Themes abspielen, solange diese Quelle lebt.
    pub fn with_audio(mut self) -> Self {
        let pkg = self.renderer.package();
        if let Some(a) = &pkg.theme.audio
            && let Some(bytes) = pkg.assets.get(&a.src)
            && let Some(path) = crate::theme_video::cache_file(&a.src, bytes)
        {
            self.audio = Some(de_media::audio::AudioPlayer::start(&path, a.volume));
        }
        self
    }
}

impl FrameSource for ThemeSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        let start = *self.started.get_or_insert_with(Instant::now);
        let sensor_ms = self
            .renderer
            .package()
            .theme
            .canvas
            .refresh_ms
            .clamp(100, 60_000) as u128;
        let due = self
            .last_read
            .is_none_or(|t| t.elapsed().as_millis() >= sensor_ms);
        self.renderer.set_anim_time(start.elapsed().as_secs_f64());
        self.videos.update(&mut self.renderer, start.elapsed());
        let image = if due {
            self.values = read_shared(&self.ids);
            self.last_read = Some(Instant::now());
            self.renderer.render(&self.values, &de_theme::clock::now())
        } else {
            self.renderer.redraw(&self.values, &de_theme::clock::now())
        };
        // Mit Video: im Takt des Videos (z. B. 24 Bilder/s), sonst im Takt des Themes.
        let delay = self
            .videos
            .frame_step()
            .unwrap_or(Duration::from_millis(self.renderer.refresh_ms() as u64));
        Ok(Frame { image, delay })
    }
}
