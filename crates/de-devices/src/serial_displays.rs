// SPDX-License-Identifier: GPL-3.0-or-later
//! Treiber für serielle Displays: Turing Smart Screen Rev. A–D und WeAct Studio.
//!
//! Die Befehle stammen aus turing-smart-screen-python (GPL-3.0, `library/lcd/lcd_comm_*.py`),
//! dort am Gerät erprobt. **Mit Display Engine ist keiner davon an einem Gerät gelaufen**;
//! alle Modelle stehen deshalb als „ungeprüft“ im Katalog und brauchen eine Zustimmung.
//!
//! Gesendet wird nur, was hier fest steht: Begrüßung, Ausrichtung „Grundstellung“,
//! Helligkeit und ganze Bilder. Kein Neustart, kein Speichern im Gerät, keine Firmware,
//! keine Teilbilder.

use crate::catalog::{Catalog, Family, Model};
use crate::display::{Display, DisplayError, check_size};
use crate::serial::{PortInfo, SerialError, SerialLink};
use image::RgbaImage;
use std::time::Duration;

const REPLY: Duration = Duration::from_secs(1);

impl From<SerialError> for DisplayError {
    fn from(e: SerialError) -> Self {
        DisplayError::Transport(e.to_string())
    }
}

fn rgb565(frame: &RgbaImage, big_endian: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity((frame.width() * frame.height() * 2) as usize);
    for p in frame.pixels() {
        let v =
            ((u16::from(p[0]) >> 3) << 11) | ((u16::from(p[1]) >> 2) << 5) | (u16::from(p[2]) >> 3);
        out.extend_from_slice(&if big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        });
    }
    out
}

/// Prozent → 0–255 wie `int(level / 100 * 255)`.
fn to_255(percent: u8) -> u8 {
    (u32::from(percent) * 255 / 100) as u8
}

/// Rev. A: Turing 3,5" (und baugleiche „UsbMonitor“).
pub mod rev_a {
    pub const HELLO: u8 = 69;
    pub const SET_BRIGHTNESS: u8 = 110;
    pub const SET_ORIENTATION: u8 = 121;
    pub const DISPLAY_BITMAP: u8 = 197;

    /// 6-Byte-Befehl mit vier 10-Bit-Koordinaten.
    pub fn cmd(cmd: u8, x: u16, y: u16, ex: u16, ey: u16) -> [u8; 6] {
        [
            (x >> 2) as u8,
            (((x & 3) << 6) + (y >> 4)) as u8,
            (((y & 15) << 4) + (ex >> 6)) as u8,
            (((ex & 63) << 2) + (ey >> 8)) as u8,
            (ey & 255) as u8,
            cmd,
        ]
    }

    pub fn hello() -> [u8; 6] {
        [HELLO; 6]
    }

    /// Größe laut Antwort auf die Begrüßung.
    pub fn size_from_hello(r: &[u8]) -> (u32, u32) {
        match r {
            [1, 1, 1, 1, 1, 1] => (320, 480),
            [2, 2, 2, 2, 2, 2] => (480, 800),
            [3, 3, 3, 3, 3, 3] => (600, 1024),
            _ => (320, 480),
        }
    }

    /// Hochkant (Grundstellung) mit Breite und Höhe.
    pub fn orientation_portrait(w: u16, h: u16) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[5] = SET_ORIENTATION;
        b[6] = 100; // Grundstellung + 100
        b[7..9].copy_from_slice(&w.to_be_bytes());
        b[9..11].copy_from_slice(&h.to_be_bytes());
        b
    }

    /// 0 ist bei Rev. A am hellsten.
    pub fn brightness(percent: u8) -> [u8; 6] {
        let abs = (25_500 - u32::from(percent) * 255) / 100;
        cmd(SET_BRIGHTNESS, abs as u16, 0, 0, 0)
    }

    pub fn bitmap_header(w: u16, h: u16) -> [u8; 6] {
        cmd(DISPLAY_BITMAP, 0, 0, w - 1, h - 1)
    }
}

/// Rev. B: XuanFang 3,5" (auch „Flagship“).
pub mod rev_b {
    pub const HELLO: u8 = 0xCA;
    pub const SET_ORIENTATION: u8 = 0xCB;
    pub const DISPLAY_BITMAP: u8 = 0xCC;
    pub const SET_BRIGHTNESS: u8 = 0xCE;

    pub fn frame(cmd: u8, payload: &[u8]) -> [u8; 10] {
        let mut b = [0u8; 10];
        b[0] = cmd;
        b[1..1 + payload.len().min(8)].copy_from_slice(&payload[..payload.len().min(8)]);
        b[9] = cmd;
        b
    }

    pub fn hello() -> [u8; 10] {
        frame(HELLO, b"HELLO")
    }

    /// Prüft die Antwort; `Some(true)`, wenn das Gerät Helligkeitsstufen 0–255 kann.
    pub fn parse_hello(r: &[u8]) -> Option<bool> {
        if r.len() != 10 || r[0] != HELLO || r[9] != HELLO || &r[1..6] != b"HELLO" {
            return None;
        }
        Some(r[6] == 0x0A && matches!(r[7], 0x11 | 0x12))
    }

    pub fn orientation_portrait() -> [u8; 10] {
        frame(SET_ORIENTATION, &[0])
    }

    pub fn brightness(percent: u8, range: bool) -> [u8; 10] {
        let v = if range {
            super::to_255(percent)
        } else {
            // Nur an/aus: 1 = aus, 0 = an.
            u8::from(percent == 0)
        };
        frame(SET_BRIGHTNESS, &[v])
    }

    pub fn bitmap_header(w: u16, h: u16) -> [u8; 10] {
        let (x1, y1) = (w - 1, h - 1);
        frame(
            DISPLAY_BITMAP,
            &[
                0,
                0,
                0,
                0,
                (x1 >> 8) as u8,
                x1 as u8,
                (y1 >> 8) as u8,
                y1 as u8,
            ],
        )
    }
}

/// Rev. C: Turing 2,1" / 2,8" / 5" / 8,8" (Nachrichten in 250-Byte-Blöcken).
pub mod rev_c {
    pub const HELLO: [u8; 12] = [
        0x01, 0xef, 0x69, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0xc5, 0xd3,
    ];
    const OPTIONS: [u8; 11] = [
        0x7d, 0xef, 0x69, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x2d,
    ];
    const SET_BRIGHTNESS: [u8; 10] = [0x7b, 0xef, 0x69, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00];
    const PRE_UPDATE_BITMAP: [u8; 7] = [0x86, 0xef, 0x69, 0x00, 0x00, 0x00, 0x01];
    const START_DISPLAY_BITMAP: u8 = 0x2c;
    const DISPLAY_BITMAP: [u8; 4] = [0xc8, 0xef, 0x69, 0x00];
    const QUERY_STATUS: [u8; 7] = [0xcf, 0xef, 0x69, 0x00, 0x00, 0x00, 0x01];

    /// Füllt auf ein Vielfaches von 250 Byte auf.
    pub fn pad(mut m: Vec<u8>, with: u8) -> Vec<u8> {
        let rest = m.len() % 250;
        if rest != 0 {
            m.resize(m.len() + 250 - rest, with);
        }
        m
    }

    pub fn hello() -> Vec<u8> {
        pad(HELLO.to_vec(), 0)
    }

    /// Antwort lesbar machen: nur druckbare Zeichen.
    pub fn hello_text(r: &[u8]) -> String {
        r.iter()
            .filter(|b| b.is_ascii_graphic() || **b == b' ')
            .map(|b| *b as char)
            .collect()
    }

    /// Startmodus Standard, nicht gespiegelt, kein Ruhezustand.
    pub fn options() -> Vec<u8> {
        let mut m = OPTIONS.to_vec();
        m.extend_from_slice(&[0, 0, 0, 0]);
        pad(m, 0)
    }

    pub fn brightness(percent: u8) -> Vec<u8> {
        let mut m = SET_BRIGHTNESS.to_vec();
        m.push(super::to_255(percent));
        pad(m, 0)
    }

    /// Größenkennung des Bildbefehls je Bildspeicher.
    pub fn size_code(w: u32, h: u32) -> Option<[u8; 2]> {
        match (w, h) {
            (480, 480) => Some([0x0E, 0x10]),
            (800, 480) => Some([0x17, 0x70]),
            (480, 1920) => Some([0x38, 0x40]),
            _ => None,
        }
    }

    /// Die Nachrichten für ein ganzes Bild; nach `payload` und nach `query` liest der Treiber
    /// je eine Antwort.
    pub struct FullFrame {
        pub pre: Vec<u8>,
        pub start: Vec<u8>,
        pub header: Vec<u8>,
        pub payload: Vec<u8>,
        pub query: Vec<u8>,
    }

    pub fn full_frame(bgra: &[u8], code: [u8; 2]) -> FullFrame {
        let mut header = DISPLAY_BITMAP.to_vec();
        header.extend_from_slice(&code);
        // Festwert aus der Vorlage: 480 * 480 / 64 = 3600.
        header.extend_from_slice(&3600u16.to_be_bytes());
        let mut payload = Vec::with_capacity(bgra.len() + bgra.len() / 249 + 250);
        for (i, chunk) in bgra.chunks(249).enumerate() {
            if i > 0 {
                payload.push(0);
            }
            payload.extend_from_slice(chunk);
        }
        FullFrame {
            pre: pad(PRE_UPDATE_BITMAP.to_vec(), 0),
            start: pad(vec![START_DISPLAY_BITMAP], START_DISPLAY_BITMAP),
            header: pad(header, 0),
            payload: pad(payload, 0),
            query: pad(QUERY_STATUS.to_vec(), 0),
        }
    }
}

/// Rev. D: Kipye Qiye 3,5".
pub mod rev_d {
    pub const SETORG: [u8; 4] = [67, 72, 0, 0];
    const SETBL: [u8; 2] = [67, 67];
    const BLOCKWRITE: [u8; 2] = [67, 65];
    pub const INTOPICMODE: [u8; 4] = [68, 0, 0, 0];
    pub const OUTPICMODE: [u8; 4] = [65, 0, 0, 0];

    pub fn brightness(percent: u8) -> Vec<u8> {
        let mut m = SETBL.to_vec();
        m.extend_from_slice(&(u16::from(percent) * 5).to_be_bytes());
        m
    }

    pub fn block(w: u16, h: u16) -> Vec<u8> {
        let mut m = BLOCKWRITE.to_vec();
        for v in [0u16, w - 1, 0, h - 1] {
            m.extend_from_slice(&v.to_be_bytes());
        }
        m
    }
}

/// WeAct Studio Display FS 3,5" (A) und 0,96" (B).
pub mod weact {
    const END: u8 = 0x0A;
    pub const VERSION_QUERY: [u8; 2] = [0x42 | 0x80, END];

    pub fn orientation_portrait() -> [u8; 3] {
        [0x02, 0, END]
    }

    /// Helligkeit mit 1 s Übergang.
    pub fn brightness(percent: u8) -> [u8; 5] {
        let ms = 1000u16.to_le_bytes();
        [0x03, super::to_255(percent), ms[0], ms[1], END]
    }

    pub fn bitmap_header(w: u16, h: u16) -> [u8; 10] {
        let (x1, y1) = ((w - 1).to_le_bytes(), (h - 1).to_le_bytes());
        [0x05, 0, 0, 0, 0, x1[0], x1[1], y1[0], y1[1], END]
    }

    pub fn version(r: &[u8]) -> Option<String> {
        (r.len() == 19).then(|| String::from_utf8_lossy(&r[1..9]).trim().to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Proto {
    RevA,
    RevB { range: bool },
    RevC { code: [u8; 2] },
    RevD,
    WeAct,
}

/// Ein serielles Display hinter einer [`SerialLink`].
pub struct SerialDisplay<L: SerialLink> {
    link: L,
    model: Model,
    proto: Proto,
    firmware: Option<String>,
}

fn proto_err(s: impl Into<String>) -> DisplayError {
    DisplayError::Protocol(s.into())
}

impl<L: SerialLink> SerialDisplay<L> {
    /// Verbindet: Begrüßung (falls das Protokoll eine hat) und Ausrichtung „Grundstellung“.
    /// Passt die Antwort nicht, wird danach nichts mehr gesendet.
    pub fn connect(mut link: L, model: Model) -> Result<Self, DisplayError> {
        let (w, h) = (model.framebuffer.width, model.framebuffer.height);
        let (w16, h16) = (w as u16, h as u16);
        let mut firmware = None;
        let proto = match model.family {
            Family::TuringRevA => {
                link.write(&rev_a::hello())?;
                let r = link.read(6, REPLY)?;
                link.flush_input();
                let size = rev_a::size_from_hello(&r);
                if size != (w, h) {
                    return Err(proto_err(format!(
                        "Das Display meldet {}×{} Pixel, im Katalog stehen {w}×{h}. Bitte das passende Modell wählen.",
                        size.0, size.1
                    )));
                }
                link.write(&rev_a::orientation_portrait(w16, h16))?;
                Proto::RevA
            }
            Family::TuringRevB => {
                link.write(&rev_b::hello())?;
                let r = link.read(10, REPLY)?;
                link.flush_input();
                let range = rev_b::parse_hello(&r).ok_or_else(|| {
                    proto_err(
                        "Das Display hat nicht wie ein XuanFang-Display (Rev. B) geantwortet.",
                    )
                })?;
                firmware = Some(format!("{:02X}{:02X}", r[6], r[7]));
                link.write(&rev_b::orientation_portrait())?;
                Proto::RevB { range }
            }
            Family::TuringRevC => {
                let code = rev_c::size_code(w, h).ok_or_else(|| {
                    proto_err("Für diese Größe ist kein Rev.-C-Bildbefehl bekannt.")
                })?;
                link.flush_input();
                let mut text = String::new();
                for _ in 0..10 {
                    link.write(&rev_c::hello())?;
                    text = rev_c::hello_text(&link.read(23, REPLY)?);
                    link.flush_input();
                    if text.starts_with("chs_") {
                        break;
                    }
                }
                if !text.starts_with("chs_") {
                    return Err(proto_err(
                        "Das Display hat nicht wie ein Turing-Display (Rev. C) geantwortet.",
                    ));
                }
                firmware = Some(text);
                link.write(&rev_c::options())?;
                Proto::RevC { code }
            }
            Family::TuringRevD => {
                link.write(&rev_d::SETORG)?;
                link.flush_input();
                Proto::RevD
            }
            Family::WeactA | Family::WeactB => {
                link.flush_input();
                link.write(&weact::VERSION_QUERY)?;
                firmware = weact::version(&link.read(19, REPLY)?);
                link.flush_input();
                link.write(&weact::orientation_portrait())?;
                Proto::WeAct
            }
            Family::TurzxUsb
            | Family::ThermalrightBulk
            | Family::LianLiAio
            | Family::LianLiTl
            | Family::CorsairLcd => {
                return Err(proto_err("kein serielles Display"));
            }
        };
        Ok(Self {
            link,
            model,
            proto,
            firmware,
        })
    }

    pub fn firmware(&self) -> Option<&str> {
        self.firmware.as_deref()
    }

    pub fn link(&self) -> &L {
        &self.link
    }
}

impl<L: SerialLink> Display for SerialDisplay<L> {
    fn model(&self) -> &Model {
        &self.model
    }

    fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError> {
        check_size(&self.model, frame)?;
        let (w, h) = (frame.width() as u16, frame.height() as u16);
        match self.proto {
            Proto::RevA => {
                self.link.write(&rev_a::bitmap_header(w, h))?;
                for c in rgb565(frame, false).chunks(usize::from(w) * 8) {
                    self.link.write(c)?;
                }
            }
            Proto::RevB { .. } => {
                self.link.write(&rev_b::bitmap_header(w, h))?;
                for c in rgb565(frame, true).chunks(usize::from(w) * 8) {
                    self.link.write(c)?;
                }
            }
            Proto::RevC { code } => {
                let mut bgra = Vec::with_capacity(frame.as_raw().len());
                for p in frame.pixels() {
                    bgra.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
                }
                let f = rev_c::full_frame(&bgra, code);
                self.link.write(&f.pre)?;
                self.link.write(&f.start)?;
                self.link.write(&f.header)?;
                self.link.write(&f.payload)?;
                self.link.read(1024, REPLY)?;
                self.link.write(&f.query)?;
                self.link.read(1024, REPLY)?;
            }
            Proto::RevD => {
                for m in [rev_d::block(w, h), rev_d::INTOPICMODE.to_vec()] {
                    self.link.write(&m)?;
                    self.link.flush_input();
                }
                for c in rgb565(frame, true).chunks(63) {
                    let mut m = Vec::with_capacity(64);
                    m.push(0x50);
                    m.extend_from_slice(c);
                    self.link.write(&m)?;
                }
                self.link.write(&rev_d::OUTPICMODE)?;
                self.link.flush_input();
            }
            Proto::WeAct => {
                self.link.write(&weact::bitmap_header(w, h))?;
                for c in rgb565(frame, false).chunks(usize::from(w) * 4) {
                    self.link.write(c)?;
                }
            }
        }
        Ok(())
    }

    fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError> {
        if percent > 100 {
            return Err(DisplayError::Brightness(percent));
        }
        match self.proto {
            Proto::RevA => self.link.write(&rev_a::brightness(percent))?,
            Proto::RevB { range } => self.link.write(&rev_b::brightness(percent, range))?,
            Proto::RevC { .. } => self.link.write(&rev_c::brightness(percent))?,
            Proto::RevD => {
                // Die Vorlage sendet den Befehl zweimal.
                let m = rev_d::brightness(percent);
                self.link.write(&m)?;
                self.link.flush_input();
                self.link.write(&m)?;
                self.link.flush_input();
            }
            Proto::WeAct => self.link.write(&weact::brightness(percent))?,
        }
        Ok(())
    }
}

/// Ein COM-Port, der zu einem seriellen Modell passt oder von einem bekannten Hersteller
/// stammt.
#[derive(Debug, Clone)]
pub struct SerialFound {
    pub port: PortInfo,
    pub model: Option<Model>,
}

impl SerialFound {
    /// Stabile Kennung: Seriennummer, sonst der Portname.
    pub fn key(&self) -> String {
        match &self.port.serial {
            Some(s) => format!("serial:{s}"),
            None => format!("serial:{}", self.port.name),
        }
    }
}

/// USB-Hersteller, deren COM-Ports als „nicht im Katalog“ angezeigt werden.
const SERIAL_VIDS: [u16; 4] = [0x1A86, 0x454D, 0x0525, 0x1D6B];

/// Hat sich ein Rev.-C-Display nach dem Aufwecken unter dieser Kennung gemeldet?
pub fn is_rev_c_awake(p: &PortInfo) -> bool {
    p.serial.as_deref() == Some("20080411")
        || (p.vid, p.pid) == (0x0525, 0xA4A7)
        || (p.vid == 0x1D6B && matches!(p.pid, 0x0121 | 0x0106))
}

/// Ordnet Ports den Katalog-Modellen zu. Liest nur.
pub fn match_ports(cat: &Catalog, ports: Vec<PortInfo>) -> Vec<SerialFound> {
    ports
        .into_iter()
        .filter_map(|port| {
            let model = cat
                .match_usb(port.vid, port.pid, port.serial.as_deref())
                .filter(|m| m.family.is_serial())
                .cloned();
            (model.is_some() || SERIAL_VIDS.contains(&port.vid))
                .then_some(SerialFound { port, model })
        })
        .collect()
}

/// Listet passende COM-Ports. Liest nur, was Windows weiß.
pub fn discover(cat: &Catalog) -> Vec<SerialFound> {
    match_ports(cat, crate::serial::list_ports())
}

/// Öffnet den Port und verbindet. Bei Rev. C wird das Display zuerst aufgeweckt: Port öffnen
/// und schließen, bis es sich unter seiner zweiten Kennung meldet (höchstens 15 s). Dabei
/// werden keine Bytes gesendet. Gibt den Port zurück, an dem das Display jetzt hängt.
#[cfg(windows)]
pub fn open(
    found: &SerialFound,
) -> Result<(SerialDisplay<crate::serial::ComPort>, String), DisplayError> {
    use crate::serial::{ComPort, list_ports};
    let model = found
        .model
        .clone()
        .ok_or_else(|| proto_err("nicht im Katalog"))?;
    let mut port = found.port.name.clone();
    if model.family == Family::TuringRevC && !is_rev_c_awake(&found.port) {
        let mut awake = None;
        for _ in 0..15 {
            drop(ComPort::open(&port));
            if let Some(p) = list_ports().into_iter().find(is_rev_c_awake) {
                awake = Some(p.name);
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        port = awake.ok_or_else(|| {
            proto_err("Das Rev.-C-Display hat sich nach dem Aufwecken nicht gemeldet.")
        })?;
        // Die Vorlage wartet nach dem Aufwecken eine Sekunde.
        std::thread::sleep(Duration::from_secs(1));
    }
    let link = ComPort::open(&port)?;
    Ok((SerialDisplay::connect(link, model)?, port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::serial::FakeSerial;

    fn model(id: &str) -> Model {
        Catalog::builtin().find(id).expect(id).clone()
    }

    fn frame(m: &Model, px: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(m.framebuffer.width, m.framebuffer.height, image::Rgba(px))
    }

    #[test]
    fn rev_a_encodes_like_the_reference() {
        // Bildbefehl für 320×480 an (0,0): Werte von Hand aus der Formel der Vorlage.
        assert_eq!(rev_a::bitmap_header(320, 480), [0, 0, 4, 253, 223, 197]);
        assert_eq!(rev_a::brightness(100), [0, 0, 0, 0, 0, 110]);
        assert_eq!(rev_a::brightness(0)[..2], [63, 0xC0]);
        assert_eq!(
            rev_a::orientation_portrait(320, 480),
            [0, 0, 0, 0, 0, 121, 100, 1, 64, 1, 224, 0, 0, 0, 0, 0]
        );
        let m = model("turing-3.5-rev-a");
        let link = FakeSerial::with_replies(vec![vec![0; 6]]);
        let mut d = SerialDisplay::connect(link, m.clone()).unwrap();
        d.show(&frame(&m, [255, 0, 0, 255])).unwrap();
        let w = &d.link().writes;
        assert_eq!(w[0], [69; 6]);
        assert_eq!(w[2], rev_a::bitmap_header(320, 480));
        // Rot in RGB565 Little Endian: 0xF800 → 00 F8; Blöcke zu 320 * 8 Byte.
        assert_eq!(&w[3][..4], &[0x00, 0xF8, 0x00, 0xF8]);
        assert_eq!(w[3].len(), 2560);
        assert_eq!(w.len(), 3 + 320 * 480 * 2 / 2560);
    }

    #[test]
    fn rev_a_rejects_other_size() {
        let link = FakeSerial::with_replies(vec![vec![2; 6]]);
        let e = SerialDisplay::connect(link, model("turing-3.5-rev-a"))
            .err()
            .unwrap();
        assert!(e.to_string().contains("480×800"));
    }

    #[test]
    fn rev_b_checks_hello_and_brightness_range() {
        let mut reply = b"\xCAHELLO\x0A\x11\x00\xCA".to_vec();
        assert_eq!(rev_b::parse_hello(&reply), Some(true));
        reply[7] = 0x01;
        assert_eq!(rev_b::parse_hello(&reply), Some(false));
        assert_eq!(rev_b::parse_hello(&[0; 10]), None);
        assert_eq!(
            rev_b::brightness(50, true),
            [0xCE, 127, 0, 0, 0, 0, 0, 0, 0, 0xCE]
        );
        assert_eq!(rev_b::brightness(0, false)[1], 1);
        assert_eq!(rev_b::brightness(30, false)[1], 0);
        assert_eq!(
            rev_b::bitmap_header(320, 480),
            [0xCC, 0, 0, 0, 0, 1, 63, 1, 223, 0xCC]
        );
        // Falsche Antwort: nach der Begrüßung wird nichts mehr gesendet.
        let link = FakeSerial::with_replies(vec![vec![0; 10]]);
        assert!(SerialDisplay::connect(link, model("xuanfang-3.5-rev-b")).is_err());
    }

    #[test]
    fn rev_c_pads_and_splits_payload() {
        assert_eq!(rev_c::hello().len(), 250);
        assert_eq!(&rev_c::hello()[..12], &rev_c::HELLO);
        let f = rev_c::full_frame(&[7u8; 600], [0x17, 0x70]);
        assert_eq!(
            &f.header[..8],
            &[0xc8, 0xef, 0x69, 0x00, 0x17, 0x70, 0x0E, 0x10]
        );
        assert!(f.start.iter().all(|b| *b == 0x2c) && f.start.len() == 250);
        // 600 Byte → 249 + 0 + 249 + 0 + 102, aufgefüllt auf 750.
        assert_eq!(f.payload.len(), 750);
        assert_eq!(f.payload[249], 0);
        assert_eq!(f.payload[499], 0);
        assert_eq!(f.payload[250], 7);
        assert_eq!(rev_c::brightness(100)[10], 255);

        let m = model("turing-5-rev-c");
        let link = FakeSerial::with_replies(vec![b"chs_5inch.dev1_rom1.87".to_vec()]);
        let mut d = SerialDisplay::connect(link, m.clone()).unwrap();
        assert_eq!(d.firmware(), Some("chs_5inch.dev1_rom1.87"));
        d.show(&frame(&m, [1, 2, 3, 255])).unwrap();
        let w = &d.link().writes;
        assert!(w.iter().all(|m| m.len() % 250 == 0));
        assert_eq!(&w[5][..4], &[3, 2, 1, 255]);
    }

    #[test]
    fn rev_c_gives_up_without_answer() {
        let link = FakeSerial::default();
        let e = SerialDisplay::connect(link, model("turing-5-rev-c"))
            .err()
            .unwrap();
        assert!(e.to_string().contains("Rev. C"));
    }

    #[test]
    fn rev_d_frames_in_63_byte_lines() {
        assert_eq!(rev_d::brightness(100), [67, 67, 1, 244]);
        assert_eq!(rev_d::block(320, 480), [67, 65, 0, 0, 1, 63, 0, 0, 1, 223]);
        let m = model("kipye-3.5-rev-d");
        let mut d = SerialDisplay::connect(FakeSerial::default(), m.clone()).unwrap();
        d.show(&frame(&m, [0, 0, 255, 255])).unwrap();
        let w = &d.link().writes;
        assert_eq!(w[0], rev_d::SETORG);
        assert_eq!(w[2], rev_d::INTOPICMODE);
        assert_eq!(w[3].len(), 64);
        assert_eq!(&w[3][..3], &[0x50, 0x00, 0x1F]);
        assert_eq!(w.last().unwrap(), &rev_d::OUTPICMODE);
    }

    #[test]
    fn weact_encodes_header_and_brightness() {
        assert_eq!(weact::brightness(100), [0x03, 255, 0xE8, 0x03, 0x0A]);
        assert_eq!(
            weact::bitmap_header(80, 160),
            [0x05, 0, 0, 0, 0, 79, 0, 159, 0, 0x0A]
        );
        let mut v = vec![0xC2];
        v.extend_from_slice(b"V1.0.2  ");
        v.resize(19, 0);
        let m = model("weact-0.96-b");
        let mut d = SerialDisplay::connect(FakeSerial::with_replies(vec![v]), m.clone()).unwrap();
        assert_eq!(d.firmware(), Some("V1.0.2"));
        d.set_brightness(40).unwrap();
        d.show(&frame(&m, [255, 255, 255, 255])).unwrap();
        let w = &d.link().writes;
        assert_eq!(w[0], weact::VERSION_QUERY);
        assert_eq!(w[1], weact::orientation_portrait());
        assert_eq!(w[2], weact::brightness(40));
        assert_eq!(w[4].len(), 80 * 4);
    }

    #[test]
    fn ports_are_matched_to_models() {
        let port = |name: &str, vid, pid, serial: Option<&str>| PortInfo {
            name: name.into(),
            vid,
            pid,
            serial: serial.map(str::to_string),
        };
        let found = match_ports(
            &Catalog::builtin(),
            vec![
                port("COM3", 0x1A86, 0x5722, Some("USB35INCHIPSV2")),
                port("COM4", 0x1A86, 0x7523, None),
                port("COM5", 0x2341, 0x0043, Some("ARDUINO")),
                port("COM6", 0x0525, 0xA4A7, Some("20080411")),
            ],
        );
        let ids: Vec<(String, Option<String>)> = found
            .iter()
            .map(|f| (f.key(), f.model.as_ref().map(|m| m.id.clone())))
            .collect();
        assert_eq!(
            ids,
            [
                (
                    "serial:USB35INCHIPSV2".into(),
                    Some("turing-3.5-rev-a".into())
                ),
                ("serial:COM4".into(), None),
                ("serial:20080411".into(), None),
            ]
        );
        assert!(is_rev_c_awake(&found[2].port));
    }

    #[test]
    fn brightness_over_100_is_refused() {
        let m = model("kipye-3.5-rev-d");
        let mut d = SerialDisplay::connect(FakeSerial::default(), m).unwrap();
        assert!(d.set_brightness(101).is_err());
    }
}
