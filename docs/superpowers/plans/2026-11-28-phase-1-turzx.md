# Phase 1 – First Real Display (TURZX USB) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Images, test images and brightness go over USB to TURZX displays (first the 9.2", PID 0092); reconnecting; consent for unverified devices.

**Architecture:** `de-devices::turzx` builds packets (fixed command list as an enum, no raw sending), `Transport` trait with `UsbTransport` (nusb/WinUSB) and `FakeTransport` (tests, recording). `TurzxDisplay<T>` implements `Display`. Test images in `de-render::patterns`.

**Tech Stack:** nusb 0.2, des 0.9 (CBC by hand), png 0.18, jpeg-encoder 0.7, chrono (local time).

**Spec:** `docs/design/2026-11-28-display-engine-design.md` (§3 devices, §7 risks)

## Global Constraints

- Allowed commands: 10 (hello), 14 (brightness), 101 (JPEG), 102 (PNG). Nothing else – no 11, 12, 13, 38–42, 98–100, 110–125, 150, 2xx, raw channel.
- Packet: 500 byte plaintext `[cmd, 0, 0x1A, 0x6D, ms since local midnight (u32 LE), arguments…]`, null padding to 504, DES-CBC key = IV = `slv3tuzx`, bytes 510–511 = `A1 1A`, payload directly afterwards in the same transmission.
- Read response with a 1024-byte buffer (ZLP); byte 0 must mirror the command number.
- PNG always RGBA (color type 6). Payload ≤ 950 000 bytes; larger → JPEG (`jpeg_width`, quality 90→75→60→45) with a transparent PNG beforehand.
- Brightness 0–100 % (sources contradict each other for >100; we stay below that).
- Models with status `ungeprueft` only after saved consent per serial number.

## Review Focus

- Manufacturer app holds the device → open fails → message names the app, no crash. (Task 3)
- Cable pulled during sending → error, `play` reconnects after re-insertion. (Task 4)
- Stale replies in the IN buffer after a crash → drain and Hello with echo check, up to 3 attempts. (Task 2)
- Photo with lots of noise → PNG > 950 000 bytes → JPEG path instead of error. (Task 2)
- Unverified model without consent → nothing is sent, message explains `--allow-unverified`. (Task 4)

---

### Task 1: Protocol
Files: `crates/de-devices/src/turzx/{mod.rs,protocol.rs}`, Test `tests/turzx_protocol.rs`
Produces: `enum Command { Hello, SetBrightness(u8), ShowJpeg{len:u32}, ShowPng{len:u32} }`, `Command::id() -> u8`, `fn plaintext(cmd:&Command, ms:u32) -> [u8;500]`, `fn packet(cmd:&Command, ms:u32) -> [u8;512]`, `fn check_reply(cmd:&Command, reply:&[u8]) -> Result<Reply, ProtocolError>`.
- [ ] Tests: Plaintext examples from the TurzxOpenSource documentation (version `0A 00 1A 6D 01 00 00 00`, brightness 60 `0E … 3C`, PNG 1024 `66 … 00 00 04 00`); DES test vector (key 133457799BBCDFF1); decrypted packet yields plaintext; bytes 504–509 null, 510–511 `A1 1A`; brightness >100 is rejected; reply with wrong echo → error.

### Task 2: Encoding, Transport, Driver
Files: `turzx/{encode.rs,display.rs}`, `transport.rs`, Tests `tests/turzx_display.rs`
Produces: `trait Transport { send(&mut self,&[u8]); receive(&mut self, Duration) -> Vec<u8>; drain(&mut self) }`, `FakeTransport` (records, replies with echo), `TurzxDisplay::connect(T, Model) -> Result<Self, DisplayError>`, `firmware()`.
- [ ] Tests: connect sends Hello and reads firmware text; show sends 102 with a valid RGBA PNG of matching size; noisy image → first transparent PNG, then 101 with JPEG 464 wide; brightness sends 14; twisted echo three times → error.

### Task 3: USB and Device Discovery
Files: `usb.rs`. Produces: `discover(&Catalog) -> Vec<Found>` (read-only), `UsbTransport::open(&Found)`.
- [ ] Manual: `display-engine devices` shows the 9.2" with serial number (reads only the USB bus).

### Task 4: CLI, Consent, Reconnecting, Test Images
`devices`, `show --device`, `brightness`, `testpattern lineal|colors`, `play` (holds image, reconnects), `--allow-unverified`; `de-render::patterns`.
- [ ] Tests: test image lineal has different marking at column 461/462; `show --device` without a device → clear message, exit 1.

### Task 5: Wrap-up
- [ ] clippy, tests, `bench` measurement with PNG encoding, test steps `docs/phases/phase-1.md`.
