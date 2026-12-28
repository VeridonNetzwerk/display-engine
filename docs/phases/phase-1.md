# Phase 1 – TURZX over USB

Status: 2026-11-28 · **I haven't sent anything to your display yet.** I only read it from the
USB list (`devices`). You perform all the steps that describe the display.

## What works now

- **USB access** via WinUSB (nusb), without a custom driver. Windows has already correctly bound your 9.2" (1cbe:0092).
- **TURZX protocol**, only with permitted commands:
  - Hello (10), brightness (14), JPEG (101), PNG overlay (102).
  - Firmware, memory and raw commands don't exist in the code at all. A Rust enum allows only these four.
- **Image encoding:**
  - Normally an RGBA PNG is sent.
  - If it's too large (more than 950,000 bytes, e.g. a photo), a transparent PNG is sent once so the layer is empty.
  - Then a JPEG comes with 4:4:4 color resolution, quality 90 → 45, 464 pixels wide.
- **Command line:**
  - `devices`: list of connected displays. Note if the manufacturer app is running.
  - `show … --device`: image to the real display.
  - `brightness 0–100 --device`: brightness.
  - `testpattern lineal|colors`: test images, also virtual.
  - `play … --device`: holds an image and automatically re-sends it after unplugging and plugging in.
- **Consent for unverified models:**
  - Without `--allow-unverified`, Display Engine sends nothing to an unverified model.
  - Consent is stored per serial number in `%APPDATA%\Display Engine\consent.toml`.
  - Your 9.2" is "externally confirmed" and doesn't need that.
- **Unknown devices** with a TURZX identifier are only listed, never described.
- **Tests:** 45 automated tests. They check the protocol byte for byte against the examples from the sources and with a simulated device. Clippy reports no warnings.
- **Measurement** see [measurements.md](../measurements.md): under 10 MB RAM, encoding included.

## What I saw (read only)

```
Device              USB-ID    Model                Status
1838a627ea9c8204    1cbe:0092 turzx-9.2-usb        externally confirmed

Note: TURZX.exe is running. The manufacturer app occupies the display; please quit it beforehand.
```

## Screenshots (virtual display)

| | |
|---|---|
| `testpattern farben --rotate 90`: corners red/green/blue/yellow, arrow points up, at the top the hidden strip | ![](../screenshots/phase-1/farben-quer.png) |
| `testpattern farben` portrait | ![](../screenshots/phase-1/farben-hoch.png) |
| `testpattern lineal` in the preview; the measuring zone lies in the hatched, hidden area | ![](../screenshots/phase-1/lineal.png) |

The preview hatches the area that, according to the sources, is hidden by the bezel. That is exactly where the ruler measures.
On the real display you can see how much of it is actually visible.

## Test steps for you (9.2")

Since Phase 2 the command line is called `de.exe` (previously `display-engine.exe`). All commands in the project folder in PowerShell. Briefly: `$de = "target\release\display-engine.exe"`.

1. **Build:** `cargo build --release`
2. **Quit the manufacturer app:** close TURZX also in the notification area (arrow at bottom right).
   Then `& $de devices`.
   **Expected:** Your display appears in the list, the note about TURZX.exe is missing.
   If it is still there, the app is still running (e.g. end it in the Task Manager).
3. **First image, ruler:** `& $de testpattern lineal --device`
   **Expected:**
   - Output "Shown on TURZX 9.2" USB (…, Firmware …)".
   - On the display a white 10-px grid.
   - At one edge cyan-yellow stripes and vertical numbers 440, 450, 460, 470.

   **Please report:**
   - the firmware value from the output
   - which numbers at the edge are still fully visible
   - whether the magenta last column is visible

   Best with a phone photo of the edge, zoomed in close. From that I determine the actual visible width; the sources say 462.
4. **Colors and rotation landscape:** `& $de testpattern farben --device --rotate 90`
   **Expected:**
   - The display held in landscape shows red at top left, green at top right, blue at bottom left and yellow at bottom right.
   - The white arrow points up.
   - Four gradients from dark to light.

   If the corners don't match, report where which color sits. Then the rotation direction differs from what the sources say.
5. **Photo (JPEG path):** `& $de show C:\Pfad\zu\foto.jpg --device --rotate 90`
   **Expected:** The photo appears sharp, without stripes or color shift.
   If the display is black or the image is shifted, please report. That would be the JPEG fallback path; command 110 I deliberately haven't implemented yet.
6. **Brightness:** `& $de brightness 20 --device`, then `& $de brightness 100 --device`
   **Expected:** The display becomes noticeably darker, then bright again. The image stays.
7. **Unplug and plug in:** `& $de play C:\Pfad\zu\foto.jpg --device --rotate 90`
   **Expected:** "Running on …".
   - Unplug the USB cable, wait a few seconds. **Expected:** "Display disconnected …".
   - Plug it in again. **Expected:** within about 5 s "Reconnected, image sent again." and the photo is back.
   - Ctrl+C ends it.
8. **Error when occupied:** Start the manufacturer app, then `& $de testpattern farben --device`.
   **Expected:** A German message that the display is occupied, with the note "Currently running: TURZX.exe". No crash.

If something looks different: copy the output and send a photo of the display. Please don't try
anything further. The Display Engine only sends the four permitted commands anyway.

## Open

- Visible width (462?) and rotation direction only certain after step 3/4. Then I set the status
  in the catalog to "confirmed".
- Video (phase 3) and possibly a one-off, announced test of command 110.
