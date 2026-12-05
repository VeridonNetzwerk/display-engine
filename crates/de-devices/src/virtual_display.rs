// SPDX-License-Identifier: GPL-3.0-or-later
//! Virtuelles Display: verhält sich wie ein Gerät, schickt aber nichts über USB.

use crate::catalog::Model;
use crate::display::{Display, DisplayError, check_size};
use image::RgbaImage;

pub struct VirtualDisplay {
    model: Model,
    last: Option<RgbaImage>,
    brightness: u8,
    frames: u64,
}

impl VirtualDisplay {
    pub fn new(model: Model) -> Self {
        Self {
            model,
            last: None,
            brightness: 100,
            frames: 0,
        }
    }

    pub fn last_frame(&self) -> Option<&RgbaImage> {
        self.last.as_ref()
    }

    pub fn brightness(&self) -> u8 {
        self.brightness
    }

    pub fn frames_shown(&self) -> u64 {
        self.frames
    }
}

impl Display for VirtualDisplay {
    fn model(&self) -> &Model {
        &self.model
    }

    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        check_size(&self.model, frame)?;
        match &mut self.last {
            Some(buf) => buf.copy_from_slice(frame.as_raw()),
            None => self.last = Some(frame.clone()),
        }
        self.frames += 1;
        Ok(())
    }

    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError> {
        if percent > 100 {
            return Err(DisplayError::Brightness(percent));
        }
        self.brightness = percent;
        Ok(())
    }
}
