# Phase 2 – UI

As of: 2026-11-28 · The program has its own window and an icon in the notification area.
**I did not send anything to your display.** I only read it from the device list.

## What works now

- **Window `display-engine.exe`** in the style of the design. It is dark and has tabs at the top, filters on the left, tiles in the middle and preview and settings on the right.
  - Tabs: Library, Editor ("soon"), Converter ("soon") and Devices.
  - The command line is now called `de.exe`.
- **To the display in 3 clicks:**
  1. The display is already selected if only one is present.
  2. Click the tile.
  3. Click "Show". A double click on the tile goes directly.
- **Library:**
  - Add images or whole folders.
  - Tiles in the aspect ratio of your display.
  - Search and filters Portrait/Landscape.
  - Missing files are marked as "File missing".
- **Real preview:** It is exactly the image that goes to the display. The strip hidden by the frame is hatched, the brightness is shown along with it.
- **Per image:** Fill, Show all or Stretch, Zoom, Offset and Reset.
- **Per display:** Installation orientation (0/90/180/270°) and brightness, which takes effect on the device immediately.
- **Display selection at the top right** with status:
  - green: ready
  - cyan: virtual
  - yellow: manufacturer app is using it, or a consent is missing
- **Devices page:**
  - Check status of each model and identifier.
  - Connected yes/no, with firmware.
  - Buttons "Show ruler" and "Show color image".
  - Consent for unverified models.
  - Warning when the manufacturer app is running.
- **Empty and error states:**
  - Empty library.
  - No display, with 3 check steps and the virtual display.
  - Nothing matches the filters.
  - Occupied, disconnected, Send failed, File missing.

  Each of these states states in plain words what is going on, and has a button for it. Technical details can be expanded.
- **Reconnect:** Display Engine searches for displays every 2 s. After plugging back in, image and brightness return on their own.
- **At startup** every display gets its last image back again; for unverified models only with consent.
- **Info area:**
  - Left click opens the window.
  - Right click shows a menu with status, open, brightness (10–100 %) and quit.
  - Closing the window is completely free. The display keeps its image.
- **Only one instance:** A second start brings the existing window to the front.
- **Languages German and English** via the settings (slider symbol at top right), switched immediately.
  - The texts are in `crates/de-ui/lang/de.json` and `en.json`.
  - A test checks that every text used is present in both languages.
- **Admin rights:** The release build asks for admin rights at startup, as requested.
- **Settings** are located in `%APPDATA%\Display Engine` (`settings.toml`, `library.toml`, `consent.toml`). A broken file is moved aside, never deleted.
- **Tests:** 63 automatic tests, Clippy without warnings.

## Measurement (release, 30 s per state)

| State | Target | Result |
|---|---|---|
| Window open, idle | ≤ 150 MB, ≤ 0.5 % | **21 MB**, 0.00 % |
| Window closed, info area only | ≤ 20 MB, ≤ 0.05 % | **12 MB**, 0.00 % |

With graphics card drawing (OpenGL) it was 134 MB and 94 MB. The graphics driver stays in memory even
after closing. That is why Display Engine now draws the window itself (software).
That is good enough for this window and costs no CPU when idle.

## Screenshots

| | |
|---|---|
| Library. The last image is again on the (virtual) display. On the right the real preview with a hidden strip. | ![](../screenshots/phase-2/bibliothek.png) |
| Devices. Your 9.2" is detected, the manufacturer app is running. Yellow at the top right: "Manufacturer app is using it". | ![](../screenshots/phase-2/geraete.png) |
| Settings | ![](../screenshots/phase-2/einstellungen.png) |
| Empty library | ![](../screenshots/phase-2/leer.png) |
| English | ![](../screenshots/phase-2/englisch.png) |

The images in the screenshots I created myself (color gradients and shapes).

## Test steps for you (9.2")

1. **Build:** `cargo build --release`.
   Then start `target\release\display-engine.exe`.
   **Expected:** Windows asks for admin rights. After that the window opens, and the icon is in the notification area at the bottom right.
2. **Let the manufacturer app keep running first.**
   **Expected:**
   - At the top right your 9.2" is shown with a yellow dot and "Manufacturer app is using it".
   - On the **Devices** page there is a yellow warning.
3. **Quit the manufacturer app**, including in the notification area.
   **Expected:** Within at most 2 seconds the dot turns green and it says "Ready".
4. **Add images:** click "Add images" on the left and select a few photos.
   **Expected:** Tiles appear, the first image is selected, and the preview is on the right.
5. **Three clicks:** click a tile, then "Display".
   **Expected:**
   - The image is on the display.
   - The tile reads "ON THE DISPLAY".
   - At the bottom it says "Shown on TURZX 9.2" USB".
6. **Double-click** on another tile.
   **Expected:** It is immediately on the display.
7. **Mounting orientation:** under "Display" switch between 90° and 270° and click "Display" each time.
   **Expected:** With one of the two the image is right-side up. Please tell me which one it is for your installation.
8. **Brightness:** move the slider.
   **Expected:** The display immediately becomes darker or brighter. Then also try it in the notification area via right-click → Brightness → 25 %.
9. **Close the window** (X).
   **Expected:**
   - The display keeps showing its image, and the icon in the notification area remains.
   - In the Task Manager (Details) `display-engine.exe` needs about 12 MB.
   - A left-click on the icon opens the window again.
10. **Unplug and plug in:** pull the USB cable and plug it back in after a few seconds.
    **Expected:** After 2–4 s the image is back by itself.
11. **Occupied:** start the manufacturer app and then click "Display" in Display Engine.
    **Expected:** A yellow notice "… is occupied" with "Try again". After quitting the manufacturer app "Try again" works.
12. **Language:** Settings (slider icon at the top right) → English.
    **Expected:** Everything is immediately in English, including the menu in the notification area.
13. **Second start:** start `display-engine.exe` once more.
    **Expected:** No second icon appears. The existing window comes to the front.
14. **Restart:** click Quit in the notification area and start the program again.
    **Expected:** Your last image is back on the display shortly after the start.

If something looks different, a screenshot or a phone photo and the step number is enough.

## What I checked myself and what I did not

- **Checked:**
  - Start, library, preview, device list, settings, empty state and English, via screenshot.
  - The last image reappears on the virtual display at startup.
  - Memory and CPU (table above).
  - Engine logic (send, reconnect, consent, occupied, unknown device) with tests.
- **Not checked:**
  - I did not click through the window. I only started it and photographed it.
  - Everything on the real display belongs to your steps above.

## Open

- Dragging and dropping files into the window is still missing. With admin rights Windows blocks that anyway in part; the buttons cover it instead.
- Autostart comes in phase 6.
- The measured value "start to first image ≤ 1.5 s" can only be measured on the real device (step 14).
