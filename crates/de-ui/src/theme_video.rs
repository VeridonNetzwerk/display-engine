// SPDX-License-Identifier: GPL-3.0-or-later
//! Plays the video layers of a theme and passes the matching image on to the renderer. Videos
//! reside in `.detheme`; for decoding they are written once into a cache in the temp folder (name =
//! checksum of the content).

use de_media::FrameSource;
use de_theme::Renderer;
use std::path::PathBuf;
use std::time::Duration;

struct Player {
    layer: usize,
    source: Box<dyn FrameSource>,
    /// Time (since start) up to which the current image is displayed.
    until: Duration,
    /// Image interval of the video (from the last image).
    step: Duration,
}

/// All video layers of a theme.
#[derive(Default)]
pub struct VideoLayers {
    players: Vec<Player>,
    /// Layer → file for which the players were built (to detect changes).
    built_for: Vec<(usize, String)>,
}

impl VideoLayers {
    /// Build players for all video layers. Videos that cannot be opened show their still image
    /// instead.
    pub fn open(renderer: &Renderer) -> Self {
        let mut v = Self::default();
        v.rebuild(renderer);
        v
    }

    /// Rebuild if video layers have changed.
    pub fn sync(&mut self, renderer: &mut Renderer) {
        if renderer.videos() != self.built_for {
            renderer.clear_video_frames();
            self.rebuild(renderer);
        }
    }

    fn rebuild(&mut self, renderer: &Renderer) {
        self.built_for = renderer.videos();
        let pkg = renderer.package();
        self.players = self
            .built_for
            .iter()
            .filter_map(|(layer, src)| {
                let bytes = pkg.assets.get(src)?;
                let path = cache_file(src, bytes)?;
                let source = de_media::open(&path).ok()?;
                Some(Player {
                    layer: *layer,
                    source,
                    until: Duration::ZERO,
                    step: Duration::ZERO,
                })
            })
            .collect();
    }

    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    /// Image interval of the fastest video (`None` before the first image or without video). The
    /// theme then draws on this tick, so that no video image arrives twice or not at all.
    pub fn frame_step(&self) -> Option<Duration> {
        self.players
            .iter()
            .map(|p| p.step)
            .filter(|s| !s.is_zero())
            .min()
    }

    /// Fast-forward images up to time `t` and pass them to the renderer.
    pub fn update(&mut self, renderer: &mut Renderer, t: Duration) {
        for p in &mut self.players {
            // Half an image time of leeway: a tick that comes one track too early still gets the
            // next image (otherwise it would show the old one twice and the next would skip one).
            let t = t + p.step / 2;
            if t < p.until {
                continue;
            }
            // Way back (e.g. window was hidden): don't catch up on everything.
            if t - p.until > Duration::from_secs(1) {
                p.until = t;
            }
            let mut last = None;
            while p.until <= t {
                match p.source.next_frame() {
                    Ok(f) => {
                        p.step = f.delay.max(de_media::MIN_DELAY);
                        p.until += p.step;
                        last = Some(f.image);
                    }
                    Err(_) => {
                        p.until = t + Duration::from_secs(3600);
                        break;
                    }
                }
            }
            if let Some(img) = last {
                renderer.set_video_frame(p.layer, img);
            }
        }
    }
}

/// Writes the video into the cache (only if it isn't there yet).
pub(crate) fn cache_file(src: &str, bytes: &[u8]) -> Option<PathBuf> {
    let ext = src.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    if !de_theme::package::VIDEO_EXTENSIONS.contains(&ext.as_str())
        && !de_theme::package::AUDIO_EXTENSIONS.contains(&ext.as_str())
    {
        return None;
    }
    // FNV-1a, 64 bit: sufficient to find identical content again.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let dir = std::env::temp_dir().join("Display Engine").join("videos");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{h:016x}-{}.{ext}", bytes.len()));
    let ok = std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64);
    if !ok {
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, bytes).ok()?;
        std::fs::rename(&tmp, &path).ok()?;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_reuses_same_content() {
        let a = cache_file("assets/a.mp4", b"abc").unwrap();
        let b = cache_file("assets/b.mp4", b"abc").unwrap();
        assert_eq!(a, b);
        assert!(cache_file("assets/a.png", b"abc").is_none());
        let _ = std::fs::remove_file(a);
    }
}
