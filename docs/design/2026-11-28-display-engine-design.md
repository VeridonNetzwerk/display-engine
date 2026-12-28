# Display Engine – Design (Architecture, UI, Phases)

As of: 2026-11-28 · Status: **Design, awaiting approval**

## 1. What it is about

Display Engine is **one** Windows program for the small USB screens in the PC case
(TURZX, Turing Smart Screen, Thermalright and similar). It replaces the individual
manufacturer apps. These apps are simple, and each has its own theme format and its
own marketplace. Display Engine is open source (GPL-3.0-or-later), runs without an account and
without internet and sends no telemetry.

**Goals**
- At least everything TurzxOpenSource can do: images, slideshow, video, background plus
  transparent foreground, local HTML scenes, websites, program windows, brightness,
  rotation, fit, zoom, offset, reconnect and command line.
- Themes with live values (CPU, GPU, RAM, temperatures, network, clock) and an editor for them.
- Several displays at once, playlists and profiles.
- A proprietary open theme format. Foreign formats can be imported and exported into several
  formats, also via a converter section. Losses during conversion are shown openly.
- A theme reaches the display with at most three clicks.
- Understandable empty and error states. German and English.
- As many displays as possible, new models as a data record instead of a code rebuild.

**Non-goals (for now)**
- macOS. Linux is not a target, but nothing unnecessary is built in for it.
- RGB control as well as fan and pump control, even though some displays can do that.
- An online catalog. It comes later as a separate project. Foreign marketplaces will never
  be hooked into.

**Anti-goals: the project would have failed on these, even if everything runs technically**
- A device is damaged, locked, or altered by a command.
- The program is noticeable in the background, in RAM, in the CPU, or through stuttering in the game.
- It outputs manufacturer files, logos, or copyrighted content.
- It claims a device has been verified, although nobody has done so.

## 2. Framework and decisions

| Topic | Decision | By whom |
|---|---|---|
| License | GPL-3.0-or-later. Foreign GPL code may be taken over with attribution. | User |
| Language | Rust (stable, MSVC toolchain). Exceptions only for Windows APIs via the `windows` crate. | User |
| Rights | **The program always runs with admin rights.** Reason: CPU temperature, fans, etc. should come from the program itself without an extra service. | User |
| Platform | Windows 10 (22H2) and 11, x64. | Claude |
| Sensor service | None. The program reads them itself. | User |
| Manufacturer files | Never shipped. Test data stays local and does not go into the repo. | User |
| Command 110 (TURZX) | Avoided first. Only if the video would otherwise stay black: an announced test step at 9.2". | Claude |
| Test reports | As a file (JSON and Markdown) plus a pre-filled GitHub issue that the user sends themselves. | Claude |

### What admin rights entail

Security rules that follow from "always runs as admin". The idea comes from libre-panel,
the code is new.

1. **Installation into `Program Files`.** Program files reside only where normal
   processes are not allowed to write.
2. **Autostart** via a task in the Task Scheduler ("at logon, with highest
   privileges"). This way no UAC prompt appears at logon. A manual start asks
   once via UAC.
3. **Nothing is executed from user folders.** Themes are pure data without scripts and
   without paths to the outside. Size limits apply. ffmpeg, if needed, comes only from the
   program folder.
4. **Web content does not run with admin rights.** HTML scenes and websites execute foreign
   JavaScript. For this, Display Engine starts its own **non-elevated**
   render process, started with the token of the Explorer shell, and only as long as such
   a source is running. That is not a service, but a temporary helper process.
5. **Command line:** `de.exe` is a small, non-elevated client. It talks over a
   named pipe with the running program. The pipe is open only for the logged-in user.
   Without a running instance it starts the program (then with UAC).
6. **Drag & Drop:** Windows blocks drag & drop from Explorer (non-elevated) into windows with
   admin rights (UIPI). Countermeasures are file selection, "watch folder", and the known
   workaround with `ChangeWindowMessageFilterEx`. Whether that works with the UI framework is
   **unverified**. Risk in Phase 2.

## 3. Architecture

### Processes

```
display-engine.exe  (Admin, runs in the background)
 ├─ Tray (Win32)              – always present, a few KB
 ├─ Engine                    – devices, pipelines, sensors, playlists, profiles
 ├─ UI window (Slint)        – only while open; closing frees the memory
 └─ Pipe server               – for de.exe and the render helper

de-render-helper.exe  (without admin, only for HTML/Web)  – WebView2 offscreen, delivers frames
de.exe                (without admin)                     – command line
```

### Building blocks (Cargo workspace)

| Crate | Task |
|---|---|
| `de-core` | Data model: displays, sources, playlists, profiles, settings (TOML in `%APPDATA%\Display Engine`) |
| `de-devices` | Device catalog (data), drivers per family, transports (WinUSB, serial, HID, later SCSI), hotplug, reconnecting, **command allowlist**, virtual display |
| `de-render` | Compositor: layers, fitting, zoom, offset, rotation, frame mask, redrawing only on change (dirty rects), text and shapes (tiny-skia, font rendering) |
| `de-media` | Image, GIF, slideshow, video decoding and H.264 encoding (Media Foundation, ffmpeg only as a fallback) |
| `de-capture` | Program window via Windows.Graphics.Capture; connection to the render helper |
| `de-sensors` | Sensors: load, RAM, network, clock (Windows APIs), GPU (NVML, D3DKMT), CPU temperature and fans via PawnIO (see risks) |
| `de-theme` | Own format `.detheme`: schema, validation, loading and saving |
| `de-convert` | Import and export of foreign formats with **loss report** |
| `de-ui` | Slint interface, tray, guided tour, help, translations |
| `de-cli` | `de.exe` |
| `de-testkit` | Test assistant, test images, reports |

### Data flow per display

```
Source(s) ──▶ Compositor ──▶ Encoder (PNG/JPEG/H.264/RGB565) ──▶ Driver ──▶ Transport
  ▲  Sensor snapshot          │ only on change                 Allowlist    USB/Serial
  └─ Theme / Playlist         └─ Preview in the UI (same image)
```

The preview in the UI shows **the same image** that goes to the display, from the same compositor.

### Devices: catalog, drivers, safety

- **Catalog as data:** `catalog/*.toml`, one file per model. It contains manufacturer,
  name, VID:PID, driver family, image memory size, visible area, JPEG width,
  capabilities (PNG, JPEG, H.264, brightness), panel orientation, **status** and
  **sources**.
  - **Status:** `confirmed` means verified on the device with the Display Engine. `externally confirmed`
    means another project has verified it, with a link. `unverified` means there is only
    documentation or records.
  - A new model of a known family needs only a new TOML file.
- **Drivers** exist per family: first TURZX USB (Win207/V1.x), then Turing serial
  Rev. A–D, WeAct, Thermalright (HID, Bulk), BeadaPanel and others.
  - Each driver knows only a fixed list of commands as a Rust enum.
  - There is **no function that sends arbitrary bytes.**
  - Firmware, file, memory, workshop-test and configuration commands are not built in at all.
  - Excluded for TURZX: 11 (only as an emergency restart after confirmation), 12, 13, 38–42,
    98–100, 125, 150, 246, 252, 253, raw channel.
- **Consent:** A device with status `unverified` is only written to once the user has
  consented. The consent applies per serial number and can be withdrawn. Before that
  only reading happens: the identifier from the USB bus.
- **Virtual display:** It is a separate driver family for each catalog size. It shows
  the image in a window with a frame mask. In addition, the **real**
  driver encoders can be run against a fake transport. This records which
  packets went to the device. This makes tests possible without hardware.
- **9.2" (PID 0092):** image memory 480×1920 for PNG. JPEG is sent at width 464. The
  visible area (about 462) is measured on the device with a ruler test image and then
  entered in the catalog. Rotation is always done on the PC, never with command 13.

### Sensors (the program reads them itself, with admin rights)

| Value | Source | Status |
|---|---|---|
| CPU load per core, RAM, uptime | `NtQuerySystemInformation`, `GlobalMemoryStatusEx` | reliably feasible |
| Network ↑/↓, drives used/free | `GetIfTable2`, `GetDiskFreeSpaceEx` | reliably feasible |
| GPU load, VRAM (all manufacturers) | D3DKMT statistics (like Task Manager) | feasibility to be checked |
| NVIDIA temperature, clock, fans, power | NVML (installed with the driver) | feasible |
| AMD GPU values | ADLX | later, effort-intensive |
| CPU temperature, power, clock; motherboard and fans | PawnIO driver and own Rust binding (like LibreHardwareMonitor) | **to be checked:** license, installation and signature of PawnIO, effort per CPU family. WinRing0 is out of the question (known to be vulnerable). |
| Drive temperatures | SMART via `DeviceIoControl` | feasible with admin rights |

Only sensors that an active theme needs are read, and only as often as it
needs them. User's reference PC: Ryzen 7 5700X3D and RTX 5060 Ti. The first
CPU temperatures therefore come from AMD Zen 3.

### Own theme format `.detheme`

- **Structure:** A ZIP with `theme.json`, `assets/` and `preview.png`. The schema is
  versioned and provided as a JSON schema in the repo, so other programs can read it.
- **Contents:** Metadata (name, author, license, tags), canvas (reference size and
  orientation) and a layer list. Possible layers: image, slideshow, video, HTML scene,
  website, program window, text, sensor value, bar, ring, graph, clock, shape.
- **Positions:** Relative to the canvas with anchors, so a theme can fit other sizes.
- **Sensor names:** Standardized like `cpu.load`, `gpu.temp`, `net.down`.
- **Formatting:** Fixed patterns instead of free format strings.
- **Foreign content:** No scripts, no absolute paths. HTML scenes are the only
  exception with JavaScript and run in the non-elevated helper.
- **Separate from the theme:** Per-display settings (brightness, rotation, fit, zoom,
  offset) belong to the display, not to the theme.

### Converter

Every importer and exporter returns a **loss report** alongside the result. It lists
every element marked as "carried over", "approximated" or "lost" along with a reason. The
UI shows the report before saving.

| Format | Import | Export | Phase | Basis |
|---|---|---|---|---|
| TURZX `.turtheme` (MS-NRBF) | yes, **own safe NRBF reader** | later, only if a round-trip is verified | 5 | bezel docs, example themes locally |
| turing-smart-screen-python (YAML and PNG) | yes | yes | 5 | repo and wiki |
| TURZX 3.5" serial `.data` | yes | no | 5 | TurzxOpenSource (MIT) |
| libre-panel `theme.json`, bezel `.bezeltheme` | yes | verify | 7 | their docs (GPL) |
| Thermalright TRCC | verify | verify | 7 | trcc-linux |
| AIDA64 / InfoPanel SensorPanel | verify | no | later | InfoPanel |

`.turtheme` is never deserialized with .NET. The reader only reads the known records,
with size and depth limits, and aborts on anything unknown with a clear message.

## 4. UI

Look like SignalRGB: dark, large previews, strong accent, every change takes effect
immediately. Structure like Wallpaper Engine. Controls modeled after SpeedScan Manager:
settings cards, switches, selection tiles, tray menu, guided tour and built-in
help. Mockup: `docs/design/ui-entwurf.html`.

```
┌ Display Engine ─[Library][Editor][Converter][Devices]────────[● 9.2" TURZX ▾]─┐
│ Filter       │  Tile grid (aspect ratio of the display)        │ Preview (live) │
│ Type         │  ┌────┐ ┌────┐ ┌────┐ ┌────┐                     │ ┌─────────────┐ │
│ Matching ✓   │  │    │ │    │ │    │ │ +  │                     │ └─────────────┘ │
│ Orientation  │  └────┘ └────┘ └────┘ └────┘                     │ Cards: Display,│
│ Source       │                                                  │ Layers, Values │
│ Tags         │                                                  │ [ Display ]    │
├──────────────┴──────────────────────────────────────────────────┴─────────────────┤
│ ▶ Playlist "Evening"  ◀ ❚❚ ▶  ⏱ 5 min   ☀ 70 %                      [Playlist …]  │
└───────────────────────────────────────────────────────────────────────────────────┘
```

- **Three clicks:**
  1. Select the display in the top right. If only one is connected, it is already selected.
  2. Click the tile.
  3. Click "Displays". A double click on the tile goes directly.
- **Tabs:** Library, Editor, Converter, Devices (with test assistant and
  status indicator), Settings via the gear icon.
- **Empty states:**
  - *No display found:* three check steps, namely quit the manufacturer app, check
    the cable, look for the device in the list. Plus a button "Open virtual display".
  - *Library empty:* "Add image, video or folder" and "Import theme".
- **Error states:** plain text about what happened, what one can do, and a button for it.
  Technical details are expandable.
- **Tray menu** as in SpeedScan Manager:
  - Header with name and display status
  - a submenu per display (theme, brightness, pause)
  - Open library, Help, Quit
- **Languages:** DE and EN as JSON files, as in SpeedScan Manager. All texts,
  graphics and icons are own, no assets from the models.

**UI framework: Slint** (own choice). It is native, renders with GPU or in software and
has a small memory footprint. With a declarative language, custom controls can be built
cleanly, and the license is GPL-3.0-compatible.
- *Rejected:* WebView2/Tauri, because even the window would need about 100–200 MB and
  several processes.
- *Rejected:* egui, because the polished look is harder to achieve there.

## 5. Measurable goals (reference PC: Ryzen 7 5700X3D, 48 GB)

Measurement is done with the built-in command `de bench`: private bytes and CPU time over 60 s
after 30 s of warm-up, window closed, all processes of Display Engine together.

| State | RAM (private) | CPU (share of the whole PC) |
|---|---|---|
| Tray only, no display | ≤ 20 MB | ≤ 0.05 % |
| 1 display, image or slideshow | ≤ 35 MB | ≤ 0.2 % |
| 1 display, sensor theme, 1 update/s | ≤ 40 MB | ≤ 0.5 % |
| 1 display, video background 25 fps (9.2") | ≤ 90 MB | ≤ 2 % |
| HTML scene or website live (with helper) | ≤ 250 MB | ≤ 4 % |
| UI window open | ≤ 150 MB | idle ≤ 0.5 % |
| After closing the window | back to the background value within 10 s | |
| Start to first image on the display | ≤ 1.5 s | |

For comparison: libre-panel 0.9 states 92–104 MB and 7–33 % of a core for the 12.3" at 25 fps. The targets are **specifications, not measured values**. Every phase reports the real numbers.

## 6. Phase plan

Each phase ends with something runnable, screenshots of the interface and numbered
test steps for your 9.2".

| Phase | Content | Result |
|---|---|---|
| **0 Foundation** | Set up Rust, workspace, catalog format, virtual display, compositor (fit, zoom, offset, rotation), `de bench`, CI tests | `de show bild.png --virtual 9.2` shows the image in the window with frame mask, with measured values |
| **1 First real display** | TURZX-USB driver with allowlist: Hello (10), PNG (102), JPEG (101), brightness (14); reconnect, hotplug; test assistant v1 with ruler, color and orientation images | Image onto the 9.2"; visible width measured and entered |
| **2 Interface** | Slint window per mockup, tray, library with tiles, filter, properties, display selection, DE/EN, empty and error states | Image onto the display in ≤ 3 clicks |
| **3 Media** | Slideshow, GIF, video background (H.264 layer) with transparent foreground, HTML scenes and websites (helper without admin), program window | Everything from TurzxOpenSource except sensors |
| **4 Sensors and themes** | Sensors (without PawnIO, then with PawnIO for Zen 3), `.detheme`, widgets, editor | Own sensor theme live on the display |
| **5 Converter** | `.turtheme`, Turing YAML and `.data` import, export to YAML, converter tab with loss report | Third-party themes run, losses visible |
| **6 Multiple displays** | Multiple displays, playlists, profiles, autostart, command line complete | Two virtual and one real display in parallel |
| **7 More hardware** | Turing serial Rev. A–D, WeAct, Thermalright, BeadaPanel … (all `ungeprüft`), test assistant with report and issue, guided tour, help | Foreign users can check their device |
| later | Shared theme catalog, AMD GPU via ADLX, further formats | |

## 7. Risks and open points

1. **Fluent video at 9.2" without command 110.** TurzxOpenSource and libre-panel describe
   different startup sequences. Will be checked in phase 3; 110 only after announcement.
2. **H.264 from Media Foundation:** Whether the decoder in the panel accepts these streams
   (profile, Annex B, value range) is unverified. Fallback: ffmpeg from the program folder.
3. **PawnIO:** License, redistribution and installation must be clarified before CPU
   temperatures are planned.
4. **Drag & drop into an admin window** (see 2.6).
5. **WebView2 offscreen with transparency:** Path and cost will be clarified at the start
   of phase 3 with a short trial.
6. **Manufacturer app is running:** It occupies the device exclusively. Display Engine
   detects this and says so in plain text.
7. **Thermalright** partly uses USB mass storage (SCSI). This will only be tackled in
   phase 7 with testers.

## 8. Left to the builder

Crate selection in detail (USB: `nusb`; serial: `serialport`; image: `image`, `png`,
`jpeg-encoder`; drawing: `tiny-skia`; font: `cosmic-text` or `fontdue`), folder structure
in the repo, structure of the tests, pipe protocol and log format.
