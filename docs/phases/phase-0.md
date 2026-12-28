# Phase 0 – Foundation

Status: 2026-11-28 · **No command is sent to real devices.** Everything runs against the virtual display.

## What works now

- **Device catalog as data:** `catalog/turzx/*.toml`, 35 TURZX-USB models.
  - Status: 9.2" (0092), 8.8" and 12.3" are "externally confirmed", all others "unverified".
  - Every model names its sources.
  - A new model only needs a new file.
- **Compositor** with fit modes (fill, show whole, stretch), zoom, offset, rotation
  (0/90/180/270) and frame mask (hidden area stays black).
- **Virtual display:** window in design orientation, brightness simulated, hidden
  area hatched.
- **Command line:** `models`, `show`, `bench`; German error messages; exit code 2 for
  usage errors, 1 for runtime errors.
- **Measurement:** `bench`, result in [measurements.md](../measurements.md). 8.6 MB RAM and
  0.18 % CPU, target met.
- **Tests:** 25 automated tests (`cargo test`), Clippy without warnings.

## Screenshots

| | |
|---|---|
| 9.2" landscape (`--rotate 90`), fill; at the top the hidden 18-px strip | ![](../screenshots/phase-0/quer-fuellen.png) |
| 9.2" portrait, show whole, brightness 60 %; on the right the hidden strip | ![](../screenshots/phase-0/hoch-einpassen-60.png) |
| 12.3" landscape (`--rotate 270`), zoom 150 %, offset −200/40 | ![](../screenshots/phase-0/quer-zoom-versatz.png) |

## Test steps for you

This phase does **not** talk to your 9.2" yet. The steps only check the program.

1. Build in the project folder:
   `cargo build --release`
2. Show models:
   `target\release\display-engine.exe models`
   **Expected:** a list with 35 lines, including `turzx-9.2-usb … 480×1920  extern bestätigt`.
3. Show any photo in landscape:
   `target\release\display-engine.exe show C:\Pfad\zu\foto.jpg --virtual turzx-9.2-usb --rotate 90`
   **Expected:** a wide window shows the photo, at the top a narrow hatched strip.
   Esc closes the window.
4. The same with `--fit contain --brightness 40`.
   **Expected:** the whole photo is visible, with a black border, and it is visibly darker.
5. Try an error:
   `target\release\display-engine.exe show gibtsnicht.png --virtual turzx-9.2`
   **Expected:** first "Bilddatei … nicht gefunden." With an existing image then "Unbekanntes
   Modell … Meinten Sie: turzx-9.2-usb …?".
6. Measure:
   `target\release\display-engine.exe bench C:\Pfad\zu\foto.jpg --virtual turzx-9.2-usb --seconds 30 --warmup 5`
   **Expected:** RAM under 35 MB, CPU under 0.2 % of the PC.

## Open and unverified

- The hidden strip (18 px) and the JPEG width (464) at 9.2" come from
  libre-panel. Measurement is done in Phase 1 on your device.
- The compositor still re-renders an unchanged image every time. Rendering only on
  changes comes with the engine in Phase 1/2.
- Error messages from the argument parser (clap) are still in English. The translation comes in
  Phase 2.
