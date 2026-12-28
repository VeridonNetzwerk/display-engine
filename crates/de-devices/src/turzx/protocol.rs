// SPDX-License-Identifier: GPL-3.0-or-later
//! Packet format of the TURZX USB displays (Win207 / "Turing V1.x").
//!
//! Sources (facts, no copied code):
//! - TurzxOpenSource `docs/win207-protocol.md` (MIT): structure, command numbers, examples.
//! - turing-smart-screen-python `lcd_comm_turing_usb.py` (GPL-3.0): null padding, key.
//! - libre-panel `docs/protocol/turzx-usb.md` (GPL-3.0): ZLP when reading, echo check,
//!   verified byte-by-byte against the manufacturer app.
//!
//! **Security:** `Command` is the complete list of what Display Engine can send to a
//! TURZX device. There is deliberately no way to send arbitrary command numbers.

use des::Des;
use des::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

/// DES key and IV of the firmware (from the sources mentioned).
const KEY: [u8; 8] = *b"slv3tuzx";
const MAGIC: [u8; 2] = [0x1A, 0x6D];
const TAIL: [u8; 2] = [0xA1, 0x1A];
pub const PACKET_LEN: usize = 512;
const PLAIN_LEN: usize = 500;

/// All commands that Display Engine sends to TURZX devices. Nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// 10: Check connection; response contains an identifier (e.g. `turzx_0001_0015`).
    Hello,
    /// 14: Brightness 0–100 %.
    SetBrightness(u8),
    /// 101: JPEG to the lower layer; payload follows the packet.
    ShowJpeg { len: u32 },
    /// 102: RGBA PNG to the upper layer (with transparency); payload follows the packet.
    ShowPng { len: u32 },
}

impl Command {
    pub fn id(&self) -> u8 {
        match self {
            Command::Hello => 10,
            Command::SetBrightness(_) => 14,
            Command::ShowJpeg { .. } => 101,
            Command::ShowPng { .. } => 102,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("Helligkeit {0} % ist größer als 100 %")]
    Brightness(u8),
    #[error("Das Display hat nicht geantwortet")]
    Empty,
    #[error("Antwort passt nicht zum Befehl (erwartet {expected}, erhalten {got})")]
    Echo { expected: u8, got: u8 },
}

/// The 500 plaintext bytes of a command. `ms` = milliseconds since local midnight.
pub fn plaintext(cmd: &Command, ms: u32) -> Result<[u8; PLAIN_LEN], ProtocolError> {
    let mut p = [0u8; PLAIN_LEN];
    p[0] = cmd.id();
    p[2..4].copy_from_slice(&MAGIC);
    p[4..8].copy_from_slice(&ms.to_le_bytes());
    match *cmd {
        Command::Hello => {}
        Command::SetBrightness(v) => {
            if v > 100 {
                return Err(ProtocolError::Brightness(v));
            }
            p[8] = v;
        }
        Command::ShowJpeg { len } | Command::ShowPng { len } => {
            p[8..12].copy_from_slice(&len.to_be_bytes());
        }
    }
    Ok(p)
}

/// Encrypted 512-byte packet (without payload).
pub fn packet(cmd: &Command, ms: u32) -> Result<[u8; PACKET_LEN], ProtocolError> {
    let plain = plaintext(cmd, ms)?;
    let mut out = [0u8; PACKET_LEN];
    out[..PLAIN_LEN].copy_from_slice(&plain); // 500..504 remains 0 = null padding
    let mut prev = KEY; // IV = key
    for block in out[..504].as_chunks_mut::<8>().0 {
        for (b, p) in block.iter_mut().zip(prev.iter()) {
            *b ^= p;
        }
        des_encrypt_block(&KEY, block);
        prev = *block;
    }
    out[510..].copy_from_slice(&TAIL);
    Ok(out)
}

/// A DES block (ECB). Public for tests with known test vectors.
pub fn des_encrypt_block(key: &[u8; 8], block: &mut [u8; 8]) {
    let cipher = Des::new_from_slice(key).expect("DES-Schlüssel hat 8 Byte");
    cipher.encrypt_block(block.into());
}

/// Verified response from the display.
#[derive(Debug, Clone)]
pub struct Reply(pub Vec<u8>);

impl Reply {
    /// Readable text from byte 8 (e.g. firmware identifier), without null bytes.
    pub fn text_after_8(&self) -> String {
        self.0
            .get(8..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&b| b != 0)
            .filter(|b| b.is_ascii_graphic() || **b == b' ')
            .map(|&b| b as char)
            .collect()
    }
}

/// Checks that a response belongs to the command sent (byte 0 = command number). A matching
/// response means "accepted", not "displayed".
pub fn check_reply(cmd: &Command, reply: &[u8]) -> Result<Reply, ProtocolError> {
    let first = *reply.first().ok_or(ProtocolError::Empty)?;
    if first != cmd.id() {
        return Err(ProtocolError::Echo {
            expected: cmd.id(),
            got: first,
        });
    }
    Ok(Reply(reply.to_vec()))
}

/// Decrypts the 504 header bytes of a packet (for tests and packet captures).
pub fn decrypt_for_tests(pk: &[u8]) -> [u8; PLAIN_LEN] {
    let cipher = Des::new_from_slice(&KEY).expect("DES-Schlüssel hat 8 Byte");
    let mut out = [0u8; 504];
    let mut prev = KEY;
    for (i, chunk) in pk[..504].as_chunks::<8>().0.iter().enumerate() {
        let mut block = *chunk;
        cipher.decrypt_block((&mut block).into());
        for (b, p) in block.iter_mut().zip(prev.iter()) {
            *b ^= p;
        }
        out[i * 8..i * 8 + 8].copy_from_slice(&block);
        prev = *chunk;
    }
    out[..PLAIN_LEN].try_into().expect("500 Byte")
}
