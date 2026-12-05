# Phase 1 – Erstes echtes Display (TURZX USB) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bilder, Testbilder und Helligkeit gehen über USB an TURZX-Displays (zuerst das 9,2", PID 0092); Wiederverbinden; Zustimmung für ungeprüfte Geräte.

**Architecture:** `de-devices::turzx` baut Pakete (feste Befehlsliste als Enum, kein Roh-Senden), `Transport`-Trait mit `UsbTransport` (nusb/WinUSB) und `FakeTransport` (Tests, Mitschnitt). `TurzxDisplay<T>` implementiert `Display`. Testbilder in `de-render::patterns`.

**Tech Stack:** nusb 0.2, des 0.9 (CBC von Hand), png 0.18, jpeg-encoder 0.7, chrono (lokale Uhrzeit).

**Spec:** `docs/design/2026-11-28-display-engine-design.md` (§3 Geräte, §7 Risiken)

## Global Constraints

- Erlaubte Befehle: 10 (Hallo), 14 (Helligkeit), 101 (JPEG), 102 (PNG). Sonst nichts – kein 11, 12, 13, 38–42, 98–100, 110–125, 150, 2xx, Raw-Kanal.
- Paket: 500 Byte Klartext `[cmd, 0, 0x1A, 0x6D, ms seit lokaler Mitternacht (u32 LE), Argumente…]`, Null-Padding auf 504, DES-CBC Schlüssel = IV = `slv3tuzx`, Bytes 510–511 = `A1 1A`, Nutzlast direkt danach in derselben Übertragung.
- Antwort mit 1024-Byte-Puffer lesen (ZLP); Byte 0 muss die Befehlsnummer spiegeln.
- PNG immer RGBA (Farbtyp 6). Nutzlast ≤ 950 000 Byte; größer → JPEG (Breite `jpeg_width`, Qualität 90→75→60→45) mit vorher durchsichtigem PNG.
- Helligkeit 0–100 % (Quellen widersprechen sich bei >100; wir bleiben darunter).
- Modelle mit Status `ungeprueft` nur nach gespeicherter Zustimmung je Seriennummer.

## Review Focus

- Hersteller-App hält das Gerät → Öffnen schlägt fehl → Meldung nennt die App, kein Absturz. (Task 3)
- Kabel während des Sendens gezogen → Fehler, `play` verbindet nach dem Einstecken neu. (Task 4)
- Veraltete Antworten im IN-Puffer nach Absturz → Leeren und Hallo mit Echo-Prüfung, bis zu 3 Versuche. (Task 2)
- Foto mit viel Rauschen → PNG > 950 000 Byte → JPEG-Weg statt Fehler. (Task 2)
- Ungeprüftes Modell ohne Zustimmung → nichts wird gesendet, Meldung erklärt `--allow-unverified`. (Task 4)

---

### Task 1: Protokoll
Files: `crates/de-devices/src/turzx/{mod.rs,protocol.rs}`, Test `tests/turzx_protocol.rs`
Produces: `enum Command { Hello, SetBrightness(u8), ShowJpeg{len:u32}, ShowPng{len:u32} }`, `Command::id() -> u8`, `fn plaintext(cmd:&Command, ms:u32) -> [u8;500]`, `fn packet(cmd:&Command, ms:u32) -> [u8;512]`, `fn check_reply(cmd:&Command, reply:&[u8]) -> Result<Reply, ProtocolError>`.
- [ ] Tests: Klartext-Beispiele aus der TurzxOpenSource-Doku (Version `0A 00 1A 6D 01 00 00 00`, Helligkeit 60 `0E … 3C`, PNG 1024 `66 … 00 00 04 00`); DES-Testvektor (Schlüssel 133457799BBCDFF1); Paket entschlüsselt ergibt Klartext; Bytes 504–509 null, 510–511 `A1 1A`; Helligkeit >100 wird abgewiesen; Antwort mit falschem Echo → Fehler.

### Task 2: Kodierung, Transport, Treiber
Files: `turzx/{encode.rs,display.rs}`, `transport.rs`, Tests `tests/turzx_display.rs`
Produces: `trait Transport { send(&mut self,&[u8]); receive(&mut self, Duration) -> Vec<u8>; drain(&mut self) }`, `FakeTransport` (zeichnet auf, antwortet mit Echo), `TurzxDisplay::connect(T, Model) -> Result<Self, DisplayError>`, `firmware()`.
- [ ] Tests: connect sendet Hallo und liest Firmware-Text; show sendet 102 mit gültigem RGBA-PNG passender Größe; Rauschbild → erst transparentes PNG, dann 101 mit JPEG 464 breit; brightness sendet 14; verdrehtes Echo dreimal → Fehler.

### Task 3: USB und Geräte-Suche
Files: `usb.rs`. Produces: `discover(&Catalog) -> Vec<Found>` (nur lesen), `UsbTransport::open(&Found)`.
- [ ] Manuell: `display-engine devices` zeigt das 9,2" mit Seriennummer (liest nur den USB-Bus).

### Task 4: CLI, Zustimmung, Wiederverbinden, Testbilder
`devices`, `show --device`, `brightness`, `testpattern lineal|farben`, `play` (hält Bild, verbindet neu), `--allow-unverified`; `de-render::patterns`.
- [ ] Tests: Testbild-Lineal hat an Spalte 461/462 unterschiedliche Markierung; `show --device` ohne Gerät → klare Meldung, Exit 1.

### Task 5: Abschluss
- [ ] clippy, Tests, Messung `bench` mit PNG-Kodierung, Testschritte `docs/phases/phase-1.md`.
