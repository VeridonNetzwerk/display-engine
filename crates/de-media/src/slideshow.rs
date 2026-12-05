// SPDX-License-Identifier: GPL-3.0-or-later
//! Diashow: Bilder eines Ordners nacheinander, jedes für eine feste Zeit.

use crate::{Frame, FrameSource, MediaError, MediaKind, kind_of, load_still};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Slideshow {
    files: Vec<PathBuf>,
    pos: usize,
    interval: Duration,
}

/// Alle Standbilder eines Ordners (nicht rekursiv), nach Name sortiert.
pub fn images_in(dir: &Path) -> Result<Vec<PathBuf>, MediaError> {
    let rd = std::fs::read_dir(dir).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => MediaError::Missing(dir.to_path_buf()),
        _ => MediaError::Unreadable(e.to_string()),
    })?;
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && kind_of(p) == Some(MediaKind::Image))
        .collect();
    files.sort();
    Ok(files)
}

impl Slideshow {
    pub fn open(dir: &Path, interval: Duration) -> Result<Self, MediaError> {
        let files = images_in(dir)?;
        if files.is_empty() {
            return Err(MediaError::Empty);
        }
        Ok(Self {
            files,
            pos: 0,
            interval: interval.max(Duration::from_secs(1)),
        })
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl FrameSource for Slideshow {
    /// Unlesbare Bilder werden übersprungen; nur wenn keines geht, kommt ein Fehler.
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        let mut last_err = MediaError::Empty;
        for _ in 0..self.files.len() {
            let path = self.files[self.pos].clone();
            self.pos = (self.pos + 1) % self.files.len();
            match load_still(&path) {
                Ok(image) => {
                    return Ok(Frame {
                        image,
                        delay: self.interval,
                    });
                }
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }
}
