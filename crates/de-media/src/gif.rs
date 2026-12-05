// SPDX-License-Identifier: GPL-3.0-or-later
//! Animierte GIFs, Bild für Bild gelesen (nicht alles auf einmal im Speicher).

use crate::{Frame, FrameSource, MAX_SIDE, MIN_DELAY, MediaError};
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, Frames, ImageDecoder};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct GifSource {
    path: PathBuf,
    frames: Frames<'static>,
    shown_any: bool,
}

fn open_frames(path: &Path) -> Result<Frames<'static>, MediaError> {
    let file = File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => MediaError::Missing(path.to_path_buf()),
        _ => MediaError::Unreadable(e.to_string()),
    })?;
    let dec =
        GifDecoder::new(BufReader::new(file)).map_err(|e| MediaError::Unreadable(e.to_string()))?;
    let (w, h) = dec.dimensions();
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(MediaError::TooLarge(w, h));
    }
    Ok(dec.into_frames())
}

// `Frames` ist als `dyn Iterator` ohne `Send` verpackt. Darin steckt aber nur der GIF-Decoder
// über `BufReader<File>` (Puffer, Zahlen, Datei), der selbst `Send` ist.
unsafe impl Send for GifSource {}

const _: () = {
    const fn assert_send<T: Send>() {}
    assert_send::<GifDecoder<BufReader<File>>>();
};

impl GifSource {
    pub fn open(path: &Path) -> Result<Self, MediaError> {
        Ok(Self {
            path: path.to_path_buf(),
            frames: open_frames(path)?,
            shown_any: false,
        })
    }
}

impl FrameSource for GifSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        for _attempt in 0..2 {
            match self.frames.next() {
                Some(Ok(f)) => {
                    self.shown_any = true;
                    let (n, d) = f.delay().numer_denom_ms();
                    let ms = n.checked_div(d).unwrap_or(100);
                    // Viele GIFs geben 0 ms an und meinen „so schnell wie üblich“ (100 ms).
                    let delay = if ms == 0 {
                        Duration::from_millis(100)
                    } else {
                        Duration::from_millis(ms as u64)
                    };
                    return Ok(Frame {
                        image: f.into_buffer(),
                        delay: delay.max(MIN_DELAY),
                    });
                }
                Some(Err(e)) => return Err(MediaError::Unreadable(e.to_string())),
                None => {
                    if !self.shown_any {
                        return Err(MediaError::Empty);
                    }
                    self.frames = open_frames(&self.path)?;
                }
            }
        }
        Err(MediaError::Empty)
    }
}
