// SPDX-License-Identifier: GPL-3.0-or-later
//! `Display`-Umsetzung für TURZX-USB-Displays.

use super::encode;
use super::protocol::{Command, ProtocolError, Reply, check_reply, packet};
use crate::catalog::Model;
use crate::display::{Display, DisplayError, check_size};
use crate::transport::Transport;
use chrono::Timelike;
use image::RgbaImage;
use std::time::Duration;

const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
const HELLO_ATTEMPTS: usize = 3;
/// Wie viele veraltete Antworten beim Lesen übersprungen werden, bevor wir aufgeben.
const STALE_SKIP: usize = 3;

pub struct TurzxDisplay<T: Transport> {
    t: T,
    model: Model,
    firmware: String,
    /// Ist die obere (PNG-)Ebene sicher durchsichtig? Sie behält ihren Inhalt über
    /// Neuverbindungen hinweg und würde ein JPEG darunter verdecken.
    overlay_clear: bool,
}

fn now_ms() -> u32 {
    let t = chrono::Local::now();
    t.num_seconds_from_midnight() * 1000 + t.timestamp_subsec_millis().min(999)
}

impl<T: Transport> TurzxDisplay<T> {
    /// Leert alte Antworten und begrüßt das Display (Befehl 10), bis zu drei Versuche.
    pub fn connect(mut t: T, model: Model) -> Result<Self, DisplayError> {
        let mut last_err = String::new();
        for _ in 0..HELLO_ATTEMPTS {
            t.drain();
            let pk = packet(&Command::Hello, now_ms()).map_err(proto)?;
            t.send(&pk)
                .map_err(|e| DisplayError::Transport(e.to_string()))?;
            match t.receive(REPLY_TIMEOUT) {
                Ok(r) => match check_reply(&Command::Hello, &r) {
                    Ok(reply) => {
                        return Ok(Self {
                            t,
                            model,
                            firmware: reply.text_after_8(),
                            overlay_clear: false,
                        });
                    }
                    Err(e) => last_err = e.to_string(),
                },
                Err(e) => last_err = e.to_string(),
            }
        }
        Err(DisplayError::Protocol(format!(
            "Das Display antwortet nicht wie erwartet ({last_err}). Läuft noch ein anderes Programm, das das Display benutzt?"
        )))
    }

    pub fn firmware(&self) -> &str {
        &self.firmware
    }

    pub fn transport(&self) -> &T {
        &self.t
    }

    fn exchange(&mut self, cmd: Command, payload: &[u8]) -> Result<Reply, DisplayError> {
        let pk = packet(&cmd, now_ms()).map_err(proto)?;
        let mut data = Vec::with_capacity(pk.len() + payload.len());
        data.extend_from_slice(&pk);
        data.extend_from_slice(payload);
        self.t
            .send(&data)
            .map_err(|e| DisplayError::Transport(e.to_string()))?;
        let mut last = ProtocolError::Empty;
        for _ in 0..=STALE_SKIP {
            let r = self
                .t
                .receive(REPLY_TIMEOUT)
                .map_err(|e| DisplayError::Transport(e.to_string()))?;
            match check_reply(&cmd, &r) {
                Ok(reply) => return Ok(reply),
                Err(e) => last = e,
            }
        }
        Err(proto(last))
    }

    /// JPEG in die untere Ebene; die obere Ebene wird vorher einmal geleert.
    fn show_jpeg(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        let width = encode::jpeg_width(self.model.jpeg_width, self.model.framebuffer.width);
        let jpg = encode::jpeg(frame, width).map_err(|e| DisplayError::Encode(e.to_string()))?;
        self.send_jpeg(&jpg)
    }

    /// Fertiges JPEG in die untere Ebene; die obere Ebene wird vorher einmal geleert.
    fn send_jpeg(&mut self, jpg: &[u8]) -> Result<(), DisplayError> {
        if !self.overlay_clear {
            let fb = self.model.framebuffer;
            let clear = encode::transparent_png(fb.width, fb.height)
                .map_err(|e| DisplayError::Encode(e.to_string()))?;
            self.exchange(
                Command::ShowPng {
                    len: Self::payload_len(&clear)?,
                },
                &clear,
            )?;
            self.overlay_clear = true;
        }
        self.exchange(
            Command::ShowJpeg {
                len: Self::payload_len(jpg)?,
            },
            jpg,
        )?;
        Ok(())
    }

    fn payload_len(data: &[u8]) -> Result<u32, DisplayError> {
        u32::try_from(data.len()).map_err(|_| DisplayError::Encode("Bild zu groß".into()))
    }
}

fn proto(e: ProtocolError) -> DisplayError {
    DisplayError::Protocol(e.to_string())
}

impl<T: Transport> Display for TurzxDisplay<T> {
    fn model(&self) -> &Model {
        &self.model
    }

    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        check_size(&self.model, frame)?;
        let png = encode::png_rgba(frame).map_err(|e| DisplayError::Encode(e.to_string()))?;
        if png.len() <= encode::MAX_PAYLOAD {
            self.exchange(
                Command::ShowPng {
                    len: Self::payload_len(&png)?,
                },
                &png,
            )?;
            self.overlay_clear = false;
            return Ok(());
        }
        // Zu groß als PNG: JPEG in die untere Ebene.
        self.show_jpeg(frame)
    }

    /// Animationen immer als JPEG (101), ohne PNG-Versuch.
    fn show_frame(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        check_size(&self.model, frame)?;
        self.show_jpeg(frame)
    }

    fn frame_encoder(&self) -> Option<crate::display::FrameEncoder> {
        let model = self.model.clone();
        Some(std::sync::Arc::new(move |frame: &RgbaImage| {
            check_size(&model, frame)?;
            let width = encode::jpeg_width(model.jpeg_width, model.framebuffer.width);
            encode::jpeg(frame, width).map_err(|e| DisplayError::Encode(e.to_string()))
        }))
    }

    fn show_encoded(&mut self, data: &[u8]) -> Result<(), DisplayError> {
        self.send_jpeg(data)
    }

    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError> {
        if percent > 100 {
            return Err(DisplayError::Brightness(percent));
        }
        self.exchange(Command::SetBrightness(percent), &[])?;
        Ok(())
    }
}
