# Phase 4 – Sensors and Themes

Status: 2026-11-29. **I haven't sent anything to your display.** Everything ran against the
virtual display and with the sensors of this PC.

All three parts are done: sensors, the own theme format with live values and the
theme editor.

## What works now

- **Sensors, read directly** (without service, without additional program):
  - Total CPU load and per core, CPU clock, RAM, uptime, network ↓/↑, drives.
  - GPU load, VRAM, GPU temperature, GPU clock and fan speed for all manufacturers, just as
    the task manager reads them.
  - For NVIDIA additionally fan speed in % and power in watts from the driver.
  - Only what a running theme needs is read.
  - All names and sources: [docs/formats/detheme.md](../formats/detheme.md#sensoren).
- **CPU temperature is still missing.** That requires the PawnIO driver, and its license,
  installation and signature haven't been checked yet. I'll build that only once that's settled.
- **Own theme format `.detheme`:**
  - A ZIP with `theme.json` and `assets/`, described in [detheme.md](../formats/detheme.md),
    plus a JSON schema for other programs.
  - Layers: surface, image, text, sensor value, bar, ring, gradient and clock.
  - Positions relative to the canvas, fonts from Windows or from the theme.
  - Pure data: no scripts, no paths going outside, size limits. Foreign or dangerous
    entries in the ZIP (`../`) are ignored and never extracted (with test).
- **Example theme "Systemmonitor"** for the 9.2" (1920×462), own design:
  CPU and GPU ring, large clock with date, RAM and VRAM bars, network gradient.
  Located in `themes/systemmonitor/`.
- **In the app:** "Add files" now also accepts `.detheme`. Themes have the badge
  THEME and keep running like videos until you show something else. They are redrawn every second. Fitting, rotation and foreground apply as with images.
- **Command line:**
  - `de sensors` lists all sensors of this PC with value, `--watch` refreshes every second.
  - `de theme check|pack|render` checks a theme, packs a folder into `.detheme` and renders
    it as PNG.
- **Theme editor** (tab "Editor", part 3):
  - Start with the template "Systemmonitor", empty at the size of the chosen display or with
    an existing `.detheme`. From the library: choose theme → "Edit in editor".
  - Canvas with live values (refreshed every second). Clicking a layer selects it, dragging moves it,
    the bottom-right corner changes the size. Edges and center snap (can be turned off).
  - Keys: arrows 1 pixel (with shift 10), Del deletes, Ctrl+D duplicates, Ctrl+Z/Ctrl+Y,
    Ctrl+S saves.
  - Layer list (topmost first) with up/down, duplicate, delete. Eight layer types to
    add, images are copied into the theme.
  - Properties per layer: position and size in pixels, colors (with suggestions), text, font
    (all Windows fonts or a custom file), sensor (list with the current values of this
    PC), range, clock pattern, alignment. Invalid input isn't applied, a red
    line says why.
  - **Show on display** saves (without dialog in `Documents\Display Engine\Themes`, if
    no file exists yet), adds the theme to the library and shows it. If the
    theme is already running on the display, Save reloads it there.
  - For unsaved changes Display Engine asks before New, Open and Quit.
- **Tests:** 125 automated tests (previously 112), Clippy without warnings.

## Measurement

Release build, virtual display, "Systemmonitor" running (1 frame/s), 20 s each:

| State | RAM | CPU | Target from the design |
|---|---|---|---|
| Window open | 45 MB | 0.04 % | – |
| Info area only | 36 MB | 0.04 % | ≤ 40 MB, ≤ 0.5 % |

With the editor open the program needs 56–74 MB. After closing the window the
editor frees its memory: 36.6 MB and 0.07 % CPU in the info area, the theme keeps running.

Drawing one frame takes 2.2 ms. Reading all sensors of this PC every second
(`de sensors --watch`) costs 0.03 % CPU.

**What I changed along the way, because the numbers didn't add up:**
- With the first font library (fontdue) the theme was at 142 MB, because it prepares
  all 5395 glyphs of Segoe UI when loading (21 MB per font style). I now use `ab_glyph`,
  which reads glyphs only when drawing.
- NVIDIA's library NVML costs 21 MB. Temperature and clock now come directly from Windows
  (1.9 MB). NVML is only loaded when a theme shows fans in % or watts.

## Screenshots

| | |
|---|---|
| "Systemmonitor" with the real values of this PC (`de theme render`) | ![](../screenshots/phase-4/systemmonitor.png) |
| In the app: theme on the virtual 9.2" | ![](../screenshots/phase-4/app-theme.png) |
| Editor: GPU value selected, properties on the right | ![](../screenshots/phase-4/editor.png) |
| Editor: select sensor, with the values of this PC | ![](../screenshots/phase-4/editor-sensor.png) |

## Test steps for you (9.2")

Before: quit the manufacturer app, including in the info area.

1. **Build:** `cargo build --release`.
2. **Sensors:** in a console `target\release\de.exe sensors`.
   **Expected:** a list with CPU, cores, RAM, network, drives and GPU values.
   **Please compare three values with the Task Manager:** CPU load, GPU temperature and
   GPU utilization. Small deviations are normal, because the points in time are not identical.
   With admin rights (Display Engine always starts this way) it should look the same. Please tell me
   if a value is missing.
3. **Pack theme:** `target\release\de.exe theme pack themes\systemmonitor Systemmonitor.detheme`.
   **Expected:** "Saved: Systemmonitor.detheme".
4. **Theme in the app:** start `display-engine.exe` → "Add files" → file type
   "Themes (.detheme)" → `Systemmonitor.detheme` → click the tile → "Display".
   **Expected:**
   - On the display there are the CPU and GPU rings, clock, date, RAM, VRAM and network.
   - The values change every second, the clock jumps to the full minute.
5. **Generate load:** start a game or a video.
   **Expected:** GPU ring and temperature rise.
6. **Close window** (X).
   **Expected:** The theme keeps running.
7. **Restart:** notification area → Exit, restart.
   **Expected:** The theme runs again shortly after startup.
8. **Broken theme:** in `themes\systemmonitor\theme.json` change `"cpu.load"` to
   `"cpu.lsat"` on one layer, then `de.exe theme check themes\systemmonitor`.
   **Expected:** "Layer …: unknown sensor "cpu.lsat"". Then undo the change.
9. **Editor:** tab "Editor" → "Start from template".
   **Expected:** The Systemmonitor theme with the values of this PC, the clock runs.
10. **Move:** click and drag the CPU ring, then enlarge it by dragging at the bottom right
    corner. Undo with Ctrl+Z.
    **Expected:** Frame and image follow the mouse, Ctrl+Z restores the old state.
11. **Own layer:** "+ Sensor value" → on the right open the list at "Sensor" → "GPU temperature".
    Set size to 80 px, color to an orange from the suggestions.
    **Expected:** The temperature appears in the middle, large and orange.
12. **On your display:** "Show on display".
    **Expected:** Your 9.2" shows exactly the theme from the editor. The file is located in
    `Documents\Display Engine\Themes`. Please tell me whether position and font size on the real
    display look like in the editor.
13. **Exit unsaved:** move something, then notification area → Exit.
    **Expected:** Question "Save changes?". "Cancel" keeps the program running, "No"
    exits without saving, "Yes" saves beforehand.

## What I have verified myself and what I have not

- **Verified:**
  - All sensors on this PC (Ryzen 7 5700X3D, RTX 5060 Ti). The GPU temperature from Windows
    matched the one from NVIDIA (32.1 °C vs. 32 °C).
  - The theme in the app via screenshot and with measurement.
  - Editor: load template, select and drag layer, add clock, switch sensor via the list,
    "Show on display" (saved, in the library, on the virtual display),
    "Edit in editor" from the library, storage after closing.
  - Loading, checking and saving themes with tests, including deliberately broken ZIP files.
- **Not verified:**
  - I tested without admin rights. Whether Windows returns different values with admin rights
    is shown in step 2.
  - Fan speed: Windows reported none here (the fans were stationary). Whether it appears
    under load is open.
  - I could not test AMD and Intel GPUs.
  - How the theme looks on the real 9.2" is covered by your steps above.
  - Not clicked through by hand in the editor: select image and font file (the logic behind
    it is tested, the Windows dialog is not), Save as, confirmation prompt on exit.
