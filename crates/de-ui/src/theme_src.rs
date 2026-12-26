// SPDX-License-Identifier: GPL-3.0-or-later
//! Ein `.detheme` als Bildquelle: liest die Sensoren, die das Theme braucht, und zeichnet es
//! im Takt des Themes neu. Animierte Themes zeichnen öfter, lesen die Sensoren aber weiter
//! nur im Takt des Themes.

use de_media::{Frame, FrameSource, MediaError};
use de_theme::model::Theme;
use de_theme::{Package, Renderer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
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
    /// Vorschau in der App: Beispielwerte, die hin und her gehen, statt Messwerten dieses PCs.
    demo: bool,
}

impl ThemeSource {
    /// `props`: Werte eigener Eigenschaften aus der Bibliothek.
    pub fn open(path: &Path, props: &BTreeMap<String, String>) -> Result<Self, MediaError> {
        let pkg = Package::load(path).map_err(|e| match e {
            de_theme::ThemeError::Missing => MediaError::Missing(path.to_path_buf()),
            other => MediaError::Unreadable(other.to_string()),
        })?;
        Ok(Self::from_package(pkg, props))
    }

    /// Wie [`Self::open`] für ein Theme, das schon im Speicher liegt (Editor).
    pub fn from_package(pkg: Package, props: &BTreeMap<String, String>) -> Self {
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
        Self {
            renderer,
            ids,
            started: None,
            last_read: None,
            values: de_sensors::Readings::new(),
            videos,
            audio: None,
            demo: false,
        }
    }

    /// Hat das Theme Balken, die zum Ton ausschlagen?
    pub fn has_visualizer(&self) -> bool {
        let layers = &self.renderer.package().theme.layers;
        layers
            .iter()
            .any(|l| matches!(&**l, de_theme::model::Layer::Visualizer { .. }))
    }

    /// Vorschau mit Beispielwerten (Balken, Ringe und Kurven bewegen sich) statt echter Werte.
    pub fn with_demo(mut self) -> Self {
        self.demo = true;
        self.renderer
            .set_media(Some(de_sensors::media::NowPlaying::demo()));
        crate::share_pack::warm(&mut self.renderer, &self.ids);
        self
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

/// Die Dateien eines Themes, wie in [`Package`].
type Assets = BTreeMap<String, Vec<u8>>;

/// Stand aus dem Editor, den das Display zeigen soll.
#[derive(Default)]
pub struct Feed {
    state: Mutex<FeedState>,
}

#[derive(Default)]
struct FeedState {
    /// Noch nicht abgeholtes Theme.
    theme: Option<Theme>,
    /// Dateien nur, wenn sie sich geändert haben (Videos sind groß).
    assets: Option<BTreeMap<String, Vec<u8>>>,
    /// Namen und Größen der zuletzt übergebenen Dateien.
    sent: Vec<(String, usize)>,
}

impl Feed {
    pub fn new(pkg: &Package) -> Self {
        let feed = Self {
            state: Mutex::default(),
        };
        feed.push(pkg);
        feed
    }

    /// Neuen Stand übergeben; ein noch nicht abgeholter älterer entfällt.
    pub fn push(&self, pkg: &Package) {
        let Ok(mut s) = self.state.lock() else { return };
        let same = s.sent.len() == pkg.assets.len()
            && s.sent
                .iter()
                .zip(&pkg.assets)
                .all(|((name, len), (n, data))| name == n && *len == data.len());
        if !same {
            s.sent = pkg
                .assets
                .iter()
                .map(|(n, d)| (n.clone(), d.len()))
                .collect();
            s.assets = Some(pkg.assets.clone());
        }
        s.theme = Some(pkg.theme.clone());
    }

    fn take(&self) -> Option<(Theme, Option<Assets>)> {
        let mut s = self.state.lock().ok()?;
        let theme = s.theme.take()?;
        Some((theme, s.assets.take()))
    }
}

/// Kürzester Bildabstand laut Einstellung „Bildrate“: mehr zu zeichnen, als gesendet wird,
/// wäre verschwendet.
static FRAME_MS: AtomicU64 = AtomicU64::new(33);

pub fn set_max_fps(fps: u32) {
    FRAME_MS.store(u64::from(1000 / fps.clamp(5, 60)), Ordering::Relaxed);
}

fn theme_step(refresh_ms: u32) -> Duration {
    Duration::from_millis(u64::from(refresh_ms).max(FRAME_MS.load(Ordering::Relaxed)))
}

/// So oft schaut das Display nach Änderungen aus dem Editor.
const FEED_STEP: Duration = Duration::from_millis(50);

/// Das Theme aus dem Editor mit echten Messwerten: Änderungen erscheinen sofort.
pub struct FeedSource {
    feed: std::sync::Arc<Feed>,
    inner: Option<ThemeSource>,
    last: Option<image::RgbaImage>,
}

impl FeedSource {
    pub fn new(feed: std::sync::Arc<Feed>) -> Self {
        Self {
            feed,
            inner: None,
            last: None,
        }
    }
}

impl FrameSource for FeedSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        let changed = match self.feed.take() {
            Some((theme, assets)) => {
                match &mut self.inner {
                    Some(src) => src.replace(theme, assets),
                    None => {
                        let assets = assets.unwrap_or_default();
                        let pkg = Package { theme, assets };
                        self.inner = Some(ThemeSource::from_package(pkg, &BTreeMap::new()));
                    }
                }
                true
            }
            None => false,
        };
        let Some(src) = &mut self.inner else {
            return Err(MediaError::Unreadable("kein Theme im Editor".into()));
        };
        // Steht alles still, wird nicht neu gezeichnet; die Engine sendet Gleiches nicht.
        if changed || src.due() || src.moving() || self.last.is_none() {
            self.last = Some(src.next_frame()?.image);
        }
        Ok(Frame {
            image: self.last.clone().unwrap_or_default(),
            delay: FEED_STEP,
        })
    }
}

impl ThemeSource {
    fn replace(&mut self, theme: Theme, assets: Option<BTreeMap<String, Vec<u8>>>) {
        let pkg = self.renderer.package_mut();
        pkg.theme = theme;
        if let Some(assets) = assets {
            pkg.assets = assets;
        }
        self.ids = self.renderer.sensors();
        self.videos.sync(&mut self.renderer);
        // Neue Sensoren gleich lesen.
        self.last_read = None;
    }

    fn sensor_interval(&self) -> u128 {
        self.renderer
            .package()
            .theme
            .canvas
            .refresh_ms
            .clamp(100, 60_000) as u128
    }

    fn due(&self) -> bool {
        self.last_read
            .is_none_or(|t| t.elapsed().as_millis() >= self.sensor_interval())
    }

    /// Bewegt sich auch ohne neue Messwerte etwas?
    fn moving(&self) -> bool {
        self.renderer.animated() || !self.renderer.videos().is_empty() || self.has_visualizer()
    }
}

impl FrameSource for ThemeSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        let start = *self.started.get_or_insert_with(Instant::now);
        let due = self.due();
        self.renderer.set_anim_time(start.elapsed().as_secs_f64());
        self.videos.update(&mut self.renderer, start.elapsed());
        let image = if self.demo {
            let t = start.elapsed().as_secs_f64();
            self.values = crate::share_pack::demo_values(&self.ids, t);
            self.renderer.render(&self.values, &de_theme::clock::now())
        } else if due {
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
            .unwrap_or(theme_step(self.renderer.refresh_ms()));
        Ok(Frame { image, delay })
    }
}

#[cfg(test)]
mod tests {
    use super::{set_max_fps, theme_step};
    use std::time::Duration;

    #[test]
    fn frame_rate_setting_limits_animated_themes() {
        set_max_fps(60);
        assert_eq!(theme_step(16), Duration::from_millis(16));
        set_max_fps(30);
        assert_eq!(theme_step(16), Duration::from_millis(33));
        // Sensor-Themes im Sekundentakt bleiben, wie sie sind.
        assert_eq!(theme_step(1000), Duration::from_millis(1000));
    }
}
