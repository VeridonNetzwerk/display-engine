// SPDX-License-Identifier: GPL-3.0-or-later
//! What is currently playing (Spotify, browser, media player …), from Windows' media controls.
//! Read-only. Only queried when a theme shows something from it, and only as long as it does.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Seconds; 0 = unknown (e.g. livestream).
    pub duration: f64,
    /// Seconds at the point in time `at`.
    pub position: f64,
    pub at: Option<Instant>,
    /// Cover image as supplied by the program (PNG or JPEG).
    pub cover: Option<Arc<Vec<u8>>>,
}

impl NowPlaying {
    /// Example track for thumbnails that others get to see.
    pub fn demo() -> Self {
        Self {
            title: "Song Title".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: 214.0,
            position: 83.0,
            ..Default::default()
        }
    }

    /// Position in the track, updated while playback continues.
    pub fn position_at(&self, now: Instant) -> f64 {
        let mut p = self.position;
        if self.playing
            && let Some(at) = self.at
        {
            p += now.saturating_duration_since(at).as_secs_f64();
        }
        if self.duration > 0.0 {
            p = p.min(self.duration);
        }
        p.max(0.0)
    }

    /// Progress in percent, `None` if the length is unknown.
    pub fn progress(&self, now: Instant) -> Option<f64> {
        (self.duration > 0.0).then(|| self.position_at(now) / self.duration * 100.0)
    }

    /// Text for `{media.…}` in theme texts.
    pub fn text(&self, key: &str, now: Instant) -> Option<String> {
        Some(match key {
            "media.title" if self.title.is_empty() => "–".into(),
            "media.title" => self.title.clone(),
            "media.artist" => self.artist.clone(),
            "media.album" => self.album.clone(),
            "media.position" => clock(self.position_at(now)),
            "media.duration" => clock(self.duration),
            _ => return None,
        })
    }
}

/// The placeholders that theme texts can use.
pub const TEXT_KEYS: [&str; 5] = [
    "media.title",
    "media.artist",
    "media.album",
    "media.position",
    "media.duration",
];

/// 83 → "1:23", from one hour on "1:01:23".
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

struct State {
    now: NowPlaying,
    wanted: Option<Instant>,
    running: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    now: NowPlaying {
        title: String::new(),
        artist: String::new(),
        album: String::new(),
        playing: false,
        duration: 0.0,
        position: 0.0,
        at: None,
        cover: None,
    },
    wanted: None,
    running: false,
});

/// For this long after the last query, retrieval keeps running.
const IDLE: Duration = Duration::from_secs(10);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Latest state. Starts retrieval in the background if needed; the first call is still empty.
pub fn current() -> NowPlaying {
    let mut s = state();
    s.wanted = Some(Instant::now());
    if !s.running {
        s.running = start();
    }
    s.now.clone()
}

#[cfg(not(windows))]
fn start() -> bool {
    false
}

#[cfg(windows)]
fn start() -> bool {
    std::thread::Builder::new()
        .name("media".into())
        .spawn(|| {
            let mut manager = None;
            loop {
                if manager.is_none() {
                    manager = win::manager().ok();
                }
                let last = state().now.clone();
                let now = manager
                    .as_ref()
                    .and_then(|m| win::read(m, &last).ok())
                    .unwrap_or_default();
                {
                    let mut s = state();
                    s.now = now;
                    if s.wanted.is_none_or(|t| t.elapsed() > IDLE) {
                        s.running = false;
                        s.now = NowPlaying::default();
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(700));
            }
        })
        .is_ok()
}

#[cfg(windows)]
mod win {
    use super::NowPlaying;
    use std::sync::Arc;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

    /// Larger is no cover.
    const MAX_COVER: u64 = 8 << 20;
    /// Seconds between 1601 (Windows time) and 1970.
    const EPOCH: f64 = 11_644_473_600.0;

    pub fn manager() -> windows::core::Result<Manager> {
        Manager::RequestAsync()?.join()
    }

    pub fn read(m: &Manager, last: &NowPlaying) -> windows::core::Result<NowPlaying> {
        let s: Session = m.GetCurrentSession()?;
        let props = s.TryGetMediaPropertiesAsync()?.join()?;
        let mut n = NowPlaying {
            title: props.Title()?.to_string(),
            artist: props.Artist()?.to_string(),
            album: props.AlbumTitle()?.to_string(),
            playing: s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
            at: Some(Instant::now()),
            ..Default::default()
        };
        if let Ok(t) = s.GetTimelineProperties() {
            let secs = |d: i64| d as f64 / 1e7;
            let start = secs(t.StartTime()?.Duration);
            n.duration = (secs(t.EndTime()?.Duration) - start).max(0.0);
            n.position = (secs(t.Position()?.Duration) - start).max(0.0);
            // Windows reports the position only occasionally; the track has been playing since
            // then.
            let updated = secs(t.LastUpdatedTime()?.UniversalTime) - EPOCH;
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64());
            if n.playing && updated > 0.0 && now > updated && now - updated < 24.0 * 3600.0 {
                n.position += now - updated;
            }
        }
        // The cover sometimes arrives a bit after the title; try again until then.
        n.cover = if n.title == last.title && n.album == last.album && last.cover.is_some() {
            last.cover.clone()
        } else {
            props.Thumbnail().and_then(|t| bytes(&t)).ok()
        };
        Ok(n)
    }

    fn bytes(r: &IRandomAccessStreamReference) -> windows::core::Result<Arc<Vec<u8>>> {
        let stream = r.OpenReadAsync()?.join()?;
        let size = stream.Size()?;
        if size == 0 || size > MAX_COVER {
            return Err(windows::core::Error::empty());
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        let got = reader.LoadAsync(size as u32)?.join()?;
        let mut buf = vec![0; got as usize];
        reader.ReadBytes(&mut buf)?;
        Ok(Arc::new(buf))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_runs_only_while_playing_and_stops_at_the_end() {
        let t = Instant::now();
        let mut n = NowPlaying {
            duration: 200.0,
            position: 50.0,
            at: Some(t),
            ..Default::default()
        };
        let later = t + Duration::from_secs(10);
        assert_eq!(n.position_at(later), 50.0);
        n.playing = true;
        assert_eq!(n.position_at(later), 60.0);
        assert_eq!(n.progress(later), Some(30.0));
        assert_eq!(n.position_at(t + Duration::from_secs(999)), 200.0);
        n.duration = 0.0;
        assert_eq!(n.progress(later), None);
    }

    #[test]
    fn texts_for_placeholders() {
        let n = NowPlaying::default();
        let t = Instant::now();
        assert_eq!(n.text("media.title", t).as_deref(), Some("–"));
        assert_eq!(n.text("media.artist", t).as_deref(), Some(""));
        assert_eq!(n.text("media.unknown", t), None);
        assert_eq!(clock(83.9), "1:23");
        assert_eq!(clock(3683.0), "1:01:23");
    }

    /// Manually: shows whether Windows is currently reporting anything (only lengths, no names).
    #[test]
    #[ignore]
    fn live() {
        current();
        std::thread::sleep(Duration::from_secs(3));
        let n = current();
        println!(
            "Titel {} Zeichen, Künstler {}, Länge {:.0} s, läuft {}, Cover {:?} Bytes",
            n.title.chars().count(),
            n.artist.chars().count(),
            n.duration,
            n.playing,
            n.cover.map(|c| c.len())
        );
    }
}
