// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket mit den Programmdateien, das in den Installer eingebettet wird.
//!
//! Eigenes, einfaches Format (wird von `build.rs` geschrieben und vom Installer gelesen):
//!
//! ```text
//! "DESETUP1"
//! je Datei: u16 Namenslänge, Name (UTF-8), u64 Größe, u64 gepackte Länge, Deflate-Daten
//! ```
//!
//! Alle Zahlen little-endian. Nur Namen aus [`FILES`] sind erlaubt.

/// Kennung am Anfang des Pakets.
pub const MAGIC: &[u8; 8] = b"DESETUP1";

/// Dateien, die der Installer ablegt und der Deinstaller wieder löscht. Andere Namen lehnt das
/// Paket ab, damit der Deinstaller sicher weiß, was ihm gehört.
pub const FILES: &[&str] = &[
    "display-engine.exe",
    "de.exe",
    "uninstall.exe",
    "LICENSE.txt",
    // Lizenz der eingebetteten PawnIO-Module (LGPL-2.1), aus crates/de-sensors/pawnio/COPYING.
    "PawnIO-Module-LICENSE.txt",
    // Offizielles Setup des Treibers PawnIO (GPL-2.0-or-later), unverändert.
    "PawnIO_setup.exe",
];

/// Eine Datei im Paket.
#[derive(Debug)]
pub struct Entry<'a> {
    pub name: String,
    pub size: u64,
    packed: &'a [u8],
}

/// Packt Dateien (Name, Inhalt). Benutzt von `build.rs` und den Tests.
#[cfg_attr(not(test), allow(dead_code))]
pub fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    for (name, data) in files {
        let z = miniz_oxide::deflate::compress_to_vec(data, 9);
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(&(z.len() as u64).to_le_bytes());
        out.extend_from_slice(&z);
    }
    out
}

fn take<'a>(buf: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
    if buf.len() < n {
        return Err("Paket ist abgeschnitten".into());
    }
    let (a, b) = buf.split_at(n);
    *buf = b;
    Ok(a)
}

fn u64_of(b: &[u8]) -> u64 {
    u64::from_le_bytes(b.try_into().unwrap_or([0; 8]))
}

/// Inhaltsverzeichnis. Ein leeres Paket (Deinstaller-Build) ergibt eine leere Liste.
pub fn list(buf: &[u8]) -> Result<Vec<Entry<'_>>, String> {
    if buf.is_empty() {
        return Ok(Vec::new());
    }
    let mut rest = buf;
    if take(&mut rest, 8)? != MAGIC {
        return Err("Unbekanntes Paketformat".into());
    }
    let mut out = Vec::new();
    while !rest.is_empty() {
        let b = take(&mut rest, 2)?;
        let n = u16::from_le_bytes([b[0], b[1]]) as usize;
        let name = String::from_utf8(take(&mut rest, n)?.to_vec())
            .map_err(|_| "Dateiname im Paket ist kein UTF-8".to_string())?;
        if !FILES.contains(&name.as_str()) {
            return Err(format!("Unerwartete Datei im Paket: {name}"));
        }
        let size = u64_of(take(&mut rest, 8)?);
        let len = u64_of(take(&mut rest, 8)?) as usize;
        let packed = take(&mut rest, len)?;
        out.push(Entry { name, size, packed });
    }
    Ok(out)
}

/// Entpackt eine Datei und prüft die Größe.
pub fn unpack(e: &Entry) -> Result<Vec<u8>, String> {
    let data = miniz_oxide::inflate::decompress_to_vec_with_limit(e.packed, e.size as usize)
        .map_err(|err| format!("{}: Paket beschädigt ({err:?})", e.name))?;
    if data.len() as u64 != e.size {
        return Err(format!("{}: falsche Größe", e.name));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keeps_names_and_contents() {
        let files = vec![
            ("de.exe".to_string(), b"MZ hallo".repeat(1000)),
            ("LICENSE.txt".to_string(), Vec::new()),
        ];
        let p = pack(&files);
        let l = list(&p).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "de.exe");
        assert_eq!(unpack(&l[0]).unwrap(), files[0].1);
        assert_eq!(unpack(&l[1]).unwrap(), Vec::<u8>::new());
        assert!(p.len() < 1000, "wird gepackt");
    }

    #[test]
    fn empty_payload_is_empty_list() {
        assert!(list(&[]).unwrap().is_empty());
    }

    #[test]
    fn rejects_foreign_names_truncation_and_wrong_magic() {
        let p = pack(&[("../böse.exe".to_string(), vec![1, 2, 3])]);
        assert!(list(&p).unwrap_err().contains("Unerwartete Datei"));
        let p = pack(&[("de.exe".to_string(), vec![7; 100])]);
        assert!(list(&p[..p.len() - 1]).is_err());
        assert!(list(b"ZIPZIPZIP").is_err());
    }
}
