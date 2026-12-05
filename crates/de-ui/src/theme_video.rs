// SPDX-License-Identifier: GPL-3.0-or-later
//! Spielt die Video-Ebenen eines Themes ab und reicht das jeweils passende Bild an den
//! Renderer weiter. Videos liegen im `.detheme`; zum Dekodieren werden sie einmal in einen
//! Zwischenspeicher im Temp-Ordner geschrieben (Name = Prüfsumme des Inhalts).

use de_media::FrameSource;
use de_theme::Renderer;
use std::path::PathBuf;
use std::time::Duration;

struct Player {
    layer: usize,
    source: Box<dyn FrameSource>,
    /// Zeitpunkt (seit Start), bis zu dem das aktuelle Bild steht.
    until: Duration,
    /// Bildabstand des Videos (vom letzten Bild).
    step: Duration,
}

/// Alle Video-Ebenen eines Themes.
#[derive(Default)]
pub struct VideoLayers {
    players: Vec<Player>,
    /// Ebene → Datei, für die die Spieler gebaut wurden (zum Erkennen von Änderungen).
    built_for: Vec<(usize, String)>,
}

impl VideoLayers {
    /// Spieler für alle Video-Ebenen bauen. Videos, die sich nicht öffnen lassen, zeigen
    /// stattdessen ihr Standbild.
    pub fn open(renderer: &Renderer) -> Self {
        let mut v = Self::default();
        v.rebuild(renderer);
        v
    }

    /// Neu bauen, falls sich Video-Ebenen geändert haben.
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

    /// Bildabstand des schnellsten Videos (`None` vor dem ersten Bild oder ohne Video). Das
    /// Theme zeichnet dann in diesem Takt, damit kein Videobild doppelt oder gar nicht kommt.
    pub fn frame_step(&self) -> Option<Duration> {
        self.players
            .iter()
            .map(|p| p.step)
            .filter(|s| !s.is_zero())
            .min()
    }

    /// Bilder bis zum Zeitpunkt `t` vorspulen und an den Renderer geben.
    pub fn update(&mut self, renderer: &mut Renderer, t: Duration) {
        for p in &mut self.players {
            // Halbe Bildzeit Spielraum: Ein Takt, der eine Spur zu früh kommt, bekommt trotzdem
            // das nächste Bild (sonst zeigte er das alte doppelt und der nächste übersprang eins).
            let t = t + p.step / 2;
            if t < p.until {
                continue;
            }
            // Weit zurück (z. B. Fenster war versteckt): nicht alles nachholen.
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

/// Schreibt das Video in den Zwischenspeicher (nur, wenn es dort noch nicht liegt).
pub(crate) fn cache_file(src: &str, bytes: &[u8]) -> Option<PathBuf> {
    let ext = src.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    if !de_theme::package::VIDEO_EXTENSIONS.contains(&ext.as_str())
        && !de_theme::package::AUDIO_EXTENSIONS.contains(&ext.as_str())
    {
        return None;
    }
    // FNV-1a, 64 Bit: genügt, um gleiche Inhalte wiederzufinden.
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
