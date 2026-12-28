# Phase 10 – Orientation derived from the theme, better TURZX conversion, faster, one license

Status: 2026-12-01. **I haven't sent anything new to your display.** There are no new
device commands.

## What has changed

- **The orientation is determined by the content.** The "Built-in" setting (0/90/180/270°) is gone.
  A landscape-oriented theme or video runs landscape, a portrait one portrait
  (`de_render::rotation_for`). Web pages are drawn landscape. Mirroring remains configurable.
- **Videos can be rotated:** `rotate` (0, 90, 180, 270, clockwise, after cropping) in video
  layers, see [`detheme.md`](../formats/detheme.md).
- **TURZX conversion:**
  - The TURZX app stores videos for landscape themes in portrait. The display engine reads the
    video size from the MP4 file and rotates the video back (verified on the first image of "APEX"
    against the still image in the theme).
  - Fonts that are not installed are looked up in the `fonts` folder of the manufacturer app on
    this PC and packed into the theme. None are shipped.
  - Individual date and time parts (year, month, day, hour, minute) as separate clock formats.
  - New sensor `gpu.vram.load` (VRAM usage in %).
  - New values without a driver: free RAM (`mem.free`), volume (`audio.volume`),
    drive temperature (`drive.<n>.temp`) and the names of CPU, GPU and RAM as text
    (`{cpu.name}` etc.).
  - Variable-font cuts like "Bahnschrift SemiBold" are recognized and drawn.
  - Numbers as in the original: the TURZX themes contain example values ("62°", "4800M",
    "888KB/s"). The format then follows suit; network speed in whole KB/s.
- **Faster:**
  - The video image is rotated once per layer in a single pass and drawn without a copy.
  - JPEG uses the CPU's SIMD instructions.
  - Animated themes run at up to 30 instead of 20 images/s.
  - One image from "APEX" (release build, without USB): theme 17 ms, JPEG 12 ms. Before, 320 ms just
    for the theme.
  - The developer build is optimized too. Before, it needed almost 1 s per image there.
  - All themes share one sensor hub. Opening plus the first image takes about 65 ms instead of
    700 ms.
- **Smooth videos on the display:**
  - Images just below the cadence (33 instead of 33.3 ms) were halved; now 2 ms of leeway applies.
  - JPEG encoding runs in its own thread while the previous image goes over USB.
  - Fine Windows timer (1 ms) only while something animated is running.
  - Videos run at their own cadence (24 images/s stay 24).
  - Measured on the 9.2" display with "APEX": 24.2 images/s (video has 24). Sending per image about
    19 ms (USB) plus 12 ms JPEG, now overlapping. Before, 15 images/s.
  - `DE_FRAME_LOG=<file>` writes frame rate, send and wait times per display every 5 s.
- **Graphics card:** Drawing costs about 17 ms on "APEX" in its own thread; videos are decoded on
  the GPU if desired ("Video framework: Hardware"). The limit is the USB transfer (about 19 ms per
  image). A GPU renderer (DirectX/Vulkan) wouldn't change that; hence there isn't one.
- **New "Sensors" page in the settings:**
  - CPU temperature and power via the PawnIO driver (pawnio.eu), with status and link.
    The driver is not shipped.
  - Game FPS (`game.fps`) via Windows events, like PresentMon.
  - Weather from Open-Meteo: location automatically via Windows or by location search, or off.
  - New sensors and texts see [`detheme.md`](../formats/detheme.md).
- **PawnIO belongs with it:**
  - The installer places the official PawnIO setup (2.2.0) in the program folder and runs it
    silently (`-install -silent`) if PawnIO is missing or older than 2.0. If that doesn't work,
    the installation still continues and shows a notice.
  - `tools/build-installer.ps1` downloads the setup once from GitHub and takes it only if
    size, SHA-256 and signature match.
  - In the app: "Install PawnIO" under Settings → Sensors starts the same setup.
    The sensors re-check every minute; a restart isn't necessary.
  - Where Windows delivers the same value just as precisely, Windows remains the source: the CPU
    clock comes, as in Task Manager, from the same CPU counters (APERF/MPERF) that PawnIO would
    read. PawnIO only provides what Windows doesn't have (temperature, power).
- **No console window** anymore, not even in the debug build.
- **Sharing:**
  - The GitHub code can be copied.
  - All themes are under **CC BY 4.0**: use, modify and pass on allowed if the author is credited.
    There is no more choice, but a short explanation with a link.
  - Converted themes carry `meta.origin`. When sharing, Display Engine asks for the original
    author and the permission. "Discover" shows both
    (`ported_from`, `original_author`, see [`store.md`](../formats/store.md)).

### Color temperature and color tint in the test assistant

- New step "Adjust colors" (second step): The display shows a color chart (white,
  gray, red, orange, yellow, green, blue, skin tone, and below that grayscale). Three sliders take effect immediately:
  **color temperature**, **red tint** and **saturation**. On cancel, the previous color balance applies again; the values are shown in the report.
- Color temperature only attenuates, never amplifies: warmer = less blue (and a little green), cooler =
  less red. White is not clipped this way.
- Red tint only shifts the amount by which red exceeds the other channels: toward blue
  (against "red looks orange") or toward green (against "red looks pink"). Gray and white remain unchanged.
- Both sliders are also available in the "Color balance" dialog.

### 9.2": Manufacturer themes squeezed instead of cropped (test)

- So far themes were shown 1:1 at manufacturer size (1920 × 480); the 18 pixels behind the
  frame (at the top in landscape) were lost, and everything sat slightly too low.
- Now as in TurzxOpenSource: output 464 × 1920 (instead of 462 visible according to libre-panel), and
  content at manufacturer size is squeezed to these 464 (480 → 464, only in this direction).
  Nothing is lost anymore, positions shift proportionally as with the manufacturer.
- Library thumbnails: short side now at least 320 pixels (previously 90 for wide
  themes), so no longer pixelated.

### CPU fan, CPU voltage, GPU voltage

- The TURZX app is not open source (TurzxOpenSource is a reimplementation without real measured values).
  The source for registers and formulas is therefore LibreHardwareMonitor (MPL-2.0).
- **CPU voltage** (`cpu.voltage`): SVI2 telemetry via PawnIO (`AMDFamily17`), AMD Zen up to
  Zen 3. Zen 4/5 and Intel provide no value.
- **GPU voltage** (`gpu.voltage`): NvAPI `ClientVoltRailsGetStatus`, NVIDIA only. Tested on the
  test PC: 0.790 V at idle (RTX 5060 Ti).
- **Mainboard fan** (`board.fan.1` … `7`) and **CPU fan** (`cpu.fan` = header 2, as
  usual on ASUS): PawnIO module `LpcIO`, only Nuvoton NCT6798D (e.g. ASUS ROG STRIX
  B550-F GAMING WIFI II).
- New number format "number with 2 decimal places" for voltages. The converter now handles
  CPUFAN, CPUVOLTAGE and GPUVOLTAGE (approximated, with a note).

## Unverified

- Whether the original switches from over 999 KB/s to MB/s is not known; all example values
  lie below it.
- For "HDDTEMP" it is assumed that the number corresponds to the drive number in Windows.
- **CPU temperature and performance:** PawnIO is not installed on the test PC. Only the formulas
  (tests) and the fact that nothing happens without the driver have been verified.
- **Game FPS:** not tried without admin rights. Which DxgKrnl events Vulkan and OpenGL games
  trigger exactly has not been verified; there the value may differ.
- **Weather:** location search and retrieval for Berlin tried out. The Windows location was
  reachable. The coordinates were only queried locally during the test, not output and not sent.
- **Installer with PawnIO:** not executed (requires admin rights and installs a driver).
  Only version comparison and test environment have been verified.
- **Color step:** on the device ±30 was not enough for color warmth, hence now ±60 (40–160).
  Whether that is sufficient is still open.
- **Squeezing to 464:** not yet viewed on the device. Whether the manufacturer app squeezes
  exactly the same way is not proven (it is not open source); TurzxOpenSource only gives the
  sizes.
- **CPU voltage and fan:** require admin rights; not tried without them. Whether the CPU fan
  is really connected to port 2 on this board is unverified.

## For later

- **Portable version:** should also require PawnIO. Check on first start and offer the
  bundled setup, as in the settings.

