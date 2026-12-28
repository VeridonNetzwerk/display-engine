# Foreign Themes: how the converter remaps them

This page describes how Display Engine converts foreign theme formats into `.detheme`
([detheme.md](detheme.md)) and what happens during export to Turing. Everything that
cannot be mapped 1:1 is listed in the report during conversion.

The sources for the formats are the publicly readable projects TurzxOpenSource,
turing-smart-screen-python, libre-panel (`docs/THEMES.md`) and Bezel (theme model in
`bezel-core`). Code from them was not adopted. I verified the mapping against their
sample files (see [Phase 5](../phases/phase-5.md)).

## Fonts that are not installed

For every font missing on this PC, the converter searches in this order:

1. next to the theme file and in its subfolders `font`/`fonts` (for TURZX also in the
   `fonts` folder of the manufacturer app, if the theme is located there),
2. in the cache `%APPDATA%\Display Engine\font-cache\`,
3. on the internet at Fontsource (`api.fontsource.org`, files from `cdn.jsdelivr.net`). There
   are only freely licensed fonts (OFL, Apache and others, including all Google Fonts). Only
   the name of the font is sent. Regular and bold are downloaded as TTF; the license is listed.

4. If it is not there, it looks up the font page on dafont.com and shows the license
   dafont states (only as a hint). You have to download it yourself: `dl.dafont.com` forbids
   automatic fetches in its robots.txt. "Open on dafont" opens the page in the browser,
   the downloaded ZIP is taken by "Select file …" directly (fonts are unpacked).

What is found, the converter packs into the theme. What is not found (e.g. DS-Digital, which
is not free) is replaced. In the list "Fonts that are not installed on this PC"
you can then pick a file for each font, as for the background video.

## Security

- `.turtheme` and `.data` are .NET BinaryFormatter files (NRBF). Display Engine has
  its own reader for them, which **only reads data and executes nothing**.
  - Only classes from the manufacturer's theme namespace, `System.Drawing.*` and
    the lists ``List`1``, ``Queue`1`` and ``ObservableCollection`1`` are allowed. Any other class
    aborts with "unknown class".
  - Limits: 64 MB file, 200 000 objects, 1024 fields per object, 48 levels of depth, 1 MB per
    text, 2 million field elements. Images at most 8192 × 8192.
- `theme.yaml` at most 1 MB, fonts at most 32 MB. Images only from the theme folder,
  fonts only from the theme folder or `fonts/` of Turing. Paths leading outside are not
  read and are reported as "lost".

## TURZX `.turtheme`

| Source | Display Engine | Note |
|---|---|---|
| Background image | Image layer, whole canvas | |
| Image elements | Image layer | |
| Text | Text layer | Font size pt × 96/72 |
| Sensor value | Sensor value layer | Unit via `ShowUnit`, as with the manufacturer as a letter behind it |
| Bar | Bar layer | |
| Arc (`ArchBar`) | Ring | Width rounded to odd, start = `startPer` × 3.6° |
| Gradient in text (`GrDirection` 1–4, `GrColor`) | `gradient`, `gradient_dir` = `GrDirection` − 1 | Gradient from `color` to `GrColor` across the text box, which GDI+ measures (kinds like `LinearGradientMode`). Diagonal remeasured on the ROG preview image, vertical and horizontal viewed on two other themes, diagonal backwards derived |
| Pointer with image (`Clock`) | Image with `rotate_from` | Image placed around the pivot `centerX/centerY` into a transparent area (pivot = centre); `angle` = angle at the smallest value (0 = top), `endAngle` = extent. Read off on two examples, not documented. Clock hands (`TIME`) not yet |
| Colors | `#RRGGBBAA` | ARGB, named .NET colors (table of the 140 web colors), system colors → grey |
| Path animations, `DataQueue`, `themePic` | – | lost, with a note |
| Game FPS (`FPS`) | `game.fps` | approximate: program in the foreground |
| Weather (`Weather`) | Text `{weather.text}` | approximate: Open-Meteo, own wording |
| Case fans, pump (`CASEFAN1–3`, `WATERPUMP`) | `board.fan.1/3/4/6` | approximate: connector assumed (ASUS, NCT6798D) |
| `APM` | `input.apm` | approximate: interpreted as key presses and mouse clicks per minute |

**Text:** The manufacturer app draws text with GDI+ `DrawString` at `(posX, posY)`. The
converter sets `gdi: true` for text layers; under Windows the Display Engine then draws them
itself with GDI+ (same font, size in pixels = pt × 96/72, edge smoothing as there). Without
GDI+ an approximation applies: 1/6 em internal spacing, baseline one Windows cap height (OS/2
`usWinAscent`) below `posY`.

**Background video:** When converting, the manufacturer app cuts a section out of the video
(`crop.rect` in pixels of the source video `SWith` × `SHeight`; in `potritMode` in the video
rotated 90° clockwise) and scales it up to the display size. The converter takes this over as
`crop` of the video layer.

Checked with a real `.turtheme` (9.2″, "Call of the Night"):
- Text: in the file's preview image (`themePic`, drawn by the manufacturer app) and in the
  Display Engine preview all text edges lie on the same pixels.
- Video: The section (0, 0, 1656 × 414 of 1920 × 480) fits best the video that the
  manufacturer app produced from it (compared with its first image; shifted sections
  fit worse). Other element types (bars, rings, diagrams) are still **unchecked** with
real files.

## TURZX `.data` (old 3.5″ themes)

- 72 dpi, so pt = px. Font Arial Bold.
- Arcs: x + 30 − offsetX, side length `archR`, width `archWidth`, start `startPer` × 3.6° + 90°.
- Bars without a height get 13 px. The CPU clock bar goes up to 8000 MHz.
- Own elements with fixed text (`valueStr`) become text layers.

## turing-smart-screen-python `theme.yaml`

- Size from `display.DISPLAY_SIZE` and `DISPLAY_ORIENTATION`.
- Without specification: `ANCHOR: lt`, `SHOW: False`, `CLOCKWISE: False`.
- Text without `BACKGROUND_IMAGE` has a color box on Turing (`BACKGROUND_COLOR`, otherwise white).
  Display Engine draws it as an area with estimated width (characters × 0.62 font size):
  **approximated**.
- `RADIAL`: frame = center ± `RADIUS`, the ring extends from `RADIUS − WIDTH` to `RADIUS`.
  Start angle = Turing angle + 90°.
- `GPU.MEMORY` (old): as text it is the used VRAM. As a bar or ring Turing means percent;
  that is lost.
- Fonts from `../../fonts/<FONT>` are embedded into the theme if they are there.
- Weather as text: `TEMPERATURE`, `TEMPERATURE_FELT`, `HUMIDITY` become `weather.temp`,
  `weather.feels`, `weather.humidity`, `WEATHER_DESCRIPTION` becomes `{weather.condition}`
  (**approximated**: weather from Display Engine instead of OpenWeatherMap). `UPDATE_TIME` is lost.
- Ping, custom Python sensors and RGB light: lost.
- Turing pads numbers on the left with spaces (`MIN_SIZE`, otherwise the default from `stats.py`, e.g.
  5 for drives). With a fixed-width font the end of the text is thus fixed; Display Engine
  therefore sets such text right-aligned up to that point.
- Numbers appear in the format of Display Engine (German comma, space before `%`).

## libre-panel `theme.json`

Recognized by `"format": "libre-panel-theme/…

  | libre-panel | Display Engine |
  |---|---|
  | `cpu.load`, `cpu.core.N.load`, `cpu.temp`, `gpu.load`, `gpu.temp`, `gpu.power`, `mem.load`, `mem.used`, `mem.total`, `net.up`, `net.down` | identical |
  | `cpu.freq`, `gpu.freq` | `cpu.clock`, `gpu.clock` |
  | `gpu.fan` (RPM), `gpu.fan.percent` | `gpu.fan.rpm`, `gpu.fan` |
  | `gpu.mem.used`, `gpu.mem.total` | `gpu.vram.used`, `gpu.vram.total` |
  | `sys.uptime` | `uptime` |
  | `disk.load`/`used`/`total` | `disk.C.…` (**approximated**: drive C:) |
  | Media, names, fans, game reports, etc. | lost |

- Switches (`switches`) count with their start value: what would only be visible when the switch
  is off is missing. Conditions on measured values (`needs`) are dropped, the element is always
  visible (**approximated**).
- Lost: `module`, `icon`, `fan`, `list`, `calendar`, `weather`, `analog`, `symbol`, `earth`
  and other special elements, hidden elements.
- Approximated: rotation, glow, shadows, surface effects, outlines, gradients (a single
  color), uppercase, automatic value range, background gradient and light field.
  There are no animations; values jump.
- The fonts of libre-panel (Barlow, JetBrains Mono, etc.) are not in the theme. If they are
  installed on the PC, they are used, otherwise Segoe UI (**approximated**).

Checked on the 138 example themes of libre-panel: all 138 can be read.

## Bezel `.bezeltheme` and `theme.json`

A `.bezeltheme` is a zip with `theme.json` and `assets/…`. `theme.json` is recognized by
`schema`, `canvas` and `elements`.

- `frame` in pixels. Text is vertically centered by the Display Engine: for `valign`
  top or bottom a strip of 1.25 × font size is placed at the edge.
- `shape` → area (ellipse as a rounded rectangle, exact only for circles), `text` →
  text, clock or measured value, `bar` → bar, `ring` → ring (angle as in the Display Engine from
  12 o'clock; counter-clockwise is **approximated**), `graph` → curve, `image` → image.
- Curves: the first color. Background video: only the still frame, nothing else.
- Measured values: `cpu.usage` → `cpu.load`, `cpu.frequency` → `cpu.clock`, `gpu.usage` →
  `gpu.load`, `gpu.temperature` → `gpu.temp`, `memory.percent`/`used`/`total` → `mem.…`,
  `system.uptime` → `uptime`, `net.up`/`down` and `gpu.power` are the same. Lost:
  `cpu.temperature`, hostname, drive throughput.
- Lost: needle (`needle`).

Checked on the 6 example themes from Bezel: all 6 can be read.

### Safety in the zip

- At most 512 files, 32 MB per file, 96 MB total unpacked, `theme.json` at most
  4 MB. Nothing more is read than allowed, regardless of what the zip header says.
- Names containing `..`, drive letters or a leading `/` are skipped. Unpacking happens only
  into memory, nothing to disk.

## Export to TURZX (`.turtheme`)

The target is the TURZX app 4.2.1.3. Class and field names with types come from real themes
of this app version (read out, not guessed); an exported file has the same 15 classes
with the same fields. **The export itself is untested in the TURZX app.**

- Only for canvases that exist in TURZX: 1920 × 480, 480 × 1920 (portrait) and 960 × 320.
- Fixed parts (background, images, fixed texts, areas) are rendered into images. Each
  contiguous group becomes its own cropped image, so that the order of the
  layers is preserved.
- Sensor values, time/date, bars and rings become TURZX elements (names and units as in
  real themes, e.g. `CPULOAD` with `%`). Measured values that TURZX does not have are lost.
- Videos appear as a still image, gradients are lost, effects are dropped (report).
- Fonts from the theme are unknown to TURZX; then Arial is used.

## Export to Turing

`de theme export-turing` and the converter tab write a folder:

- `theme.yaml`. The size is the Turing size with the closest aspect ratio
  (1920 × 462 → 8.8″ landscape, 1920 × 480).
- `background.png` contains all fixed layers (areas, images, texts), the backgrounds of the
  bars and the traces of the rings. If a fixed text lies over a value, it lies below it
  afterwards; the report announces this.
- `preview.png`.
- Each Turing value can only occur once. Further layers with the same value and values that
  Turing does not know (e.g. gradients) are lost.
- Fonts from the theme are copied along, otherwise the export takes Roboto from Turing.
- In the Turing program itself the export is **not yet verified**.

## Export to libre-panel and Bezel

Both formats know the same basic building blocks as Display Engine. Therefore every layer
is preserved individually, nothing is rendered into an image. Field names according to `docs/THEMES.md` of
libre-panel and `crates/bezel-themes/src/dto.rs` of Bezel. With the programs themselves the
result is **unverified**. Only verified is that the own import reads the files back exactly the same
way (tests `libre_panel_export_reads_back`, `bezel_export_reads_back`).

- **libre-panel:** Folder `<Name> (libre-panel)` with `theme.json` (`"format":
  "libre-panel-theme/1"`, `display.model: "custom"`) and `assets/`. Text: `x` depending on `align`,
  `y` = top edge of the row. Fonts from Windows are converted to Barlow (`builtin:`), embedded
  fonts are copied along. Rings: angle from 3 o'clock (start − 90°).
- **Bezel:** `.bezeltheme` (zip with `theme.json` and `assets/`), `schema: 1`, colors
  `#rrggbbaa`. Text gets the whole frame with `valign: "middle"`. Rings: angles as in the
  Display Engine. Rotation is lost.
- For both: drive C: becomes the system or main drive (approximated), videos become a
  still image, animations and sound are lost, own properties apply with their value.
- TURZX `.data` (old 3.5″ themes) is not written: There is no verified template of all the
  fields that the old app expects for it.
