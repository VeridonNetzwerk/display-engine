// SPDX-License-Identifier: GPL-3.0-or-later
//! Transport layer: sends finished bytes and reads responses.
//! `FakeTransport` replaces the device in tests and when recording.

use std::collections::VecDeque;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("USB-Verbindung getrennt oder gestört: {0}")]
    Io(String),
    #[error("Keine Antwort innerhalb von {0:?}")]
    Timeout(Duration),
}

pub trait Transport {
    /// Sends bytes in **one** transmission (packet and payload together).
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError>;
    /// Reads a response.
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError>;
    /// Discards leftover responses.
    fn drain(&mut self);
}

/// Recorded transmission.
#[derive(Debug, Clone)]
pub struct Sent {
    pub command: u8,
    pub data: Vec<u8>,
}

/// Fake transport: records everything and answers commands.
pub struct FakeTransport {
    sent: Vec<Sent>,
    replies: VecDeque<Vec<u8>>,
    echo_text: Option<String>,
    drained: usize,
}

impl FakeTransport {
    /// Answers every command with a correct echo and `text` from byte 8.
    pub fn echoing(text: &str) -> Self {
        Self {
            sent: Vec::new(),
            replies: VecDeque::new(),
            echo_text: Some(text.into()),
            drained: 0,
        }
    }

    /// Answers in order with the given responses.
    pub fn with_replies(replies: Vec<Vec<u8>>) -> Self {
        Self {
            sent: Vec::new(),
            replies: replies.into(),
            echo_text: None,
            drained: 0,
        }
    }

    pub fn sent(&self) -> &[Sent] {
        &self.sent
    }

    pub fn sent_commands(&self) -> Vec<u8> {
        self.sent.iter().map(|s| s.command).collect()
    }

    /// Payload (everything after the 512-byte packet) of transmission `i`.
    pub fn payload(&self, i: usize) -> &[u8] {
        &self.sent[i].data[512..]
    }

    pub fn last_payload(&self) -> &[u8] {
        self.payload(self.sent.len() - 1)
    }

    /// Length field (plaintext 8..12, big endian) of the last packet.
    pub fn last_length_field(&self) -> u32 {
        let pt = crate::turzx::protocol::decrypt_for_tests(&self.sent.last().unwrap().data[..512]);
        u32::from_be_bytes(pt[8..12].try_into().unwrap())
    }

    pub fn drained(&self) -> usize {
        self.drained
    }
}

impl Transport for FakeTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let pt = crate::turzx::protocol::decrypt_for_tests(&data[..512]);
        self.sent.push(Sent {
            command: pt[0],
            data: data.to_vec(),
        });
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, TransportError> {
        if let Some(r) = self.replies.pop_front() {
            return Ok(r);
        }
        match (&self.echo_text, self.sent.last()) {
            (Some(text), Some(last)) => {
                let mut r = vec![0u8; 512];
                r[0] = last.command;
                r[1] = 0xC8;
                let t = text.as_bytes();
                r[8..8 + t.len()].copy_from_slice(t);
                Ok(r)
            }
            _ => Err(TransportError::Timeout(timeout)),
        }
    }

    fn drain(&mut self) {
        self.drained += 1;
    }
}
