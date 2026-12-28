# Theme Format `.detheme` (Version 1)

A `.detheme` is a ZIP file containing:

| File | Required | Contents |
|---|---|---|
| `theme.json` | yes | Structure of the theme, see [Schema](detheme-1.schema.json) |
| `assets/<name>` | no | Images (PNG, JPEG) and fonts (TTF, OTF), no subfolders |
| `preview.png` | no | Preview image at full theme size (longest side at most 1920 pixels). The library and "Discover" show it without loading the theme; older, smaller preview images are ignored and the theme is rendered. |
| `preview.gif` | no | Short preview animation, only in files that the Display Engine uploads for sharing. It is skipped when loading; the server stores it separately. |

The easiest way to build a theme is in the **Editor** of Display Engine (tab "Editor"). For building by hand, a folder with the same files also works. `de theme pack <folder> <file.detheme>`
packs it, `de theme check <file>` checks it, `de theme render <file> --out image.png` draws
it once with the real values of the PC.

## Rules

- **Pure data.** There are no scripts, no expressions and no paths outside the theme.
  Unknown fields are an error.
- **Limits:** at most 256 files, 32 MB per file, 96 MB in total, 256 layers, canvas
  16–4096 pixels per side. Images are decoded at most up to 4096 pixels per side.
- **Other files in the ZIP** (e.g. from packing programs) are ignored and never extracted.
- **Positions** (`rect`) are fractions of the canvas from 0 to 1. Font sizes, radii and
  ring thicknesses are fractions of the canvas height. This way a theme also fits other resolutions.
- **Colors** as `#rrggbb` or `#rrggbbaa`.
- **Fonts:** a family installed in Windows (`Segoe UI`) or a file in the theme
  (`assets/myfont.ttf`). If the family is missing, Display Engine uses Segoe UI.

## Layers

| `type` | Shows | Important fields |
|---|---|---|
| `rect` | Area | `color`, `radius` |
| `image` | Image from `assets/` | `src`, `cover` (fill instead of showing in full) |
| `video` | Video from `assets/` (MP4, M4V, MOV, WMV, AVI, MKV), plays in a loop | `src`, `cover`, `poster` (still image from `assets/`, as long as the video is not playing), `crop` (crop of the video as proportions `x`, `y`, `w`, `h`; does not apply to `poster`), `rotate` (0, 90, 180 or 270: rotate the video image clockwise after `crop`, e.g. for videos stored in portrait orientation) |
| `text` | Fixed text; `{cpu.name}`, `{gpu.name}`, `{mem.name}` are replaced by the names of this PC (e.g. "Ryzen 7 5700X3D", "RTX 3080 Ti", "32G"), `{weather.text}` ("Partly cloudy 20° northeast wind"), `{weather.condition}` and `{weather.place}` by the current weather | `text`, `style` |
| `sensor` | Sensor value as text | `sensor`, `format` (`value_unit`, `value` or a number without a unit: `mb`, `gb`, `ghz`, `kb_s`, `mb_s`, `gb0` = whole GB), `prefix`, `suffix`, `style` |
| `bar` | Bar | `sensor`, `min`, `max`, `color`, `background`, `radius`, `vertical` |
| `ring` | Arc | `sensor`, `min`, `max`, `color`, `background`, `thickness`, `start`, `sweep` |
| `graph` | Curve | `sensor`, `min`, `max`, `color`, `points` |
| `clock` | Time/date | `format`: `time`, `time_seconds`, `date_long`, `date_short`, `date_iso`, `weekday`, `weekday_short`, `weekday_short_en`, `year`, `month`, `day`, `hour`, `hour12`, `minute`, `second` (the last six two-digit; `hour12` in 12-hour format) |

`style`: `font`, `bold`, `size`, `color`, `align` (`left`, `center`, `right`), `gdi` (optional, `true`: set it like Windows GDI+ `DrawString`, for themes from the TURZX app; the rectangle then hangs left/center/right and at the top on the GDI+ line box, and the text is not scaled down; fonts from the theme are loaded directly from the file for this), `gradient` (optional, second color: gradient from `color` to it across the text box) and `gradient_dir` (`0` horizontal, `1` vertical, `2` diagonal from top left, `3` diagonal from top right). Text that is too long
is drawn smaller so that it fits in `rect`.

## Which display (`meta.display`)

Optional: identifier from the device catalog, e.g. `turzx-9.2-usb`. In the editor the field is
called "Made for"; the canvas then gets the full size of the image memory (on the 9.2″
1920 × 480, of which 462 lines are visible). A theme that is made for the selected display
or has exactly its image memory size counts as a match in the library and is shown 1:1;
the hidden border is dropped.

## Your own version of a theme (`meta.fork_of`)

Optional. A "fork" is your own version of another theme, created with **Fork** in
the library or in "Discover". `fork_of` names the model: `id` (identifier in "Discover",
empty if the model was not shared), `name` and `author`. If the fork is shared,
the server checks the identifier and "Discover" shows "Fork of …" with the original.

## Effects and animation (`fx`)

Every layer can have an `fx` object. All fields are optional; if `fx` is missing, the default applies.

| Field | Default | Meaning |
|---|---|---|
| `name` | empty | Name in the editor's layer list |
| `hidden` | `false` | Don't draw the layer |
| `opacity` | `1` | Opacity 0–1 |
| `rotate` | `0` | Rotation in degrees around the center of the layer (−360 to 360) |
| `anim` | `none` | `pulse`, `blink`, `spin`, `scroll_left`, `scroll_right`, `scroll_up`, `scroll_down`, `shake`, `float`, `breathe` |
| `period` | `2` | Duration of one cycle in seconds (0.1–600) |
| `amount` | `0.5` | Strength 0–1 (not for `spin` and `scroll_*`) |
| `show_if` | – | Show only if this yes/no property is on |
| `color_from` | – | Color from this color property |
| `text_from` | – | Text from this text property (only `text`) |
| `opacity_from` | – | Opacity additionally from this slider property (share between `min` and `max`) |
| `segments` | `0` | `bar`, `ring`: split into that many sections with gaps (0 = continuous) |
| `reverse` | `false` | `bar`: fills from the right or from the top |
| `square` | `false` | `ring`: square instead of round ends |
| `fill` | – | `graph`: color of the area under the line (otherwise line color, translucent) |
| `border`, `border_width` | –, `0` | `graph`: border in this color and width (share of the canvas height) |
| `line_width` | `0` | `graph`: line width as a share of the canvas height (0 = default) |
| `rotate_from` | – | Pointer: sensor that additionally rotates the layer around its center (e.g. speedometer needle as an image, pivot point in the image center) |
| `rotate_min` / `rotate_max` | `0` / `100` | Pointer: value range; `rotate_min` rotates by 0°, `rotate_max` by `rotate_sweep` |
| `rotate_sweep` | `0` | Pointer: degrees clockwise over the whole range (−720 to 720); start angle is `rotate` |

If a layer has an animation, the Display Engine redraws the theme 20 times per second.
The sensors are still only read at the rate of `canvas.refresh_ms`.

## Custom properties (`properties`)

Values that are set later in the library on the right under "Properties", without changing the theme. The library stores the values per entry; the theme remains unchanged.

```json
"properties": [
  { "id": "akzent", "label": "Akzentfarbe", "type": "color", "value": "#5865f2" },
  { "id": "uhr", "label": "Uhr zeigen", "type": "toggle", "value": true },
  { "id": "hell", "label": "Helligkeit Rahmen", "type": "slider", "min": 0, "max": 100, "value": 80 },
  { "id": "gruss", "label": "Begrüßung", "type": "text", "value": "Hallo" }
]
```

- `id`: a–z, A–Z, 0–9, `_` and `-`, at most 32 characters, unique. At most 32 properties.
- `label`: at most 48 characters. Text values at most 200 characters.
- Links (`show_if` etc.) must point to a property of the matching type, otherwise the
  theme is invalid.

## Sound (`audio`)

```json
"audio": { "src": "assets/regen.mp3", "volume": 0.8 }
```

- `src`: file in the package under `assets/` (MP3, WAV, M4A, AAC, WMA, FLAC or OGG).
- `volume`: 0 to 1, default 1. In addition, the volume and mute from the settings apply.
- The sound loops through the PC's speakers as long as the theme is shown on a display
  (not in the preview in the program).

## Sensors


| Name | Unit | Source |
|---|---|---|
| `cpu.load`, `cpu.core.<n>.load` | % | Performance counters (like Task Manager) |
| `cpu.clock` | MHz | Performance counters |
| `cpu.temp`, `cpu.power` | °C, W | PawnIO driver (must be installed, admin rights), see below |
| `cpu.fan`, `cpu.fan.percent`, `board.fan.<n>` | RPM, % | Mainboard chip Nuvoton NCT6798D via PawnIO; CPU fan = connector 2 (ASUS), % = duty cycle |
| `game.fps` | frames/s | Program in the foreground, Windows events (ETW), admin rights |
| `input.apm` | per minute | Pressed keys and mouse buttons of the last 60 s; only the count is tallied |
| `weather.temp`, `weather.feels`, `weather.humidity`, `weather.wind` | °C, °C, %, km/h | Open-Meteo, see below |
| `mem.load`, `mem.used`, `mem.total`, `mem.free` | %, bytes | Windows |
| `audio.volume` | % | Volume of the default speaker (0 when muted), Core Audio |
| `drive.<n>.temp` | °C | Temperature of physical drive n (`\.\PhysicalDrive<n>`), without a driver |
| `uptime` | seconds | Windows |
| `net.down`, `net.up` | bytes/s | Performance counters, all network cards |
| `disk.<Laufwerk>.load/used/free/total` | %, bytes | Windows, fixed drives only |
| `gpu.load`, `gpu.vram.used` | %, bytes | Performance counters of the main GPU |
| `gpu.vram.total` | bytes | DXGI |
| `gpu.vram.load` | % | used / total (from the two values above) |
| `gpu.temp`, `gpu.clock`, `gpu.fan.rpm` | °C, MHz, RPM | D3DKMT (Windows, all manufacturers) |
| `gpu.fan`, `gpu.power` | %, W | NVIDIA only, via NVML from the driver |

The main GPU is the one with the most dedicated VRAM. Values that do not exist on a PC are
shown by a theme as "–".

**CPU temperature and power** is read by Display Engine via the driver
[PawnIO](https://pawnio.eu). The driver is not included. Only two unmodified, signed modules
from the official release are embedded (`AMDFamily17`, `IntelMSR`, LGPL-2.1,
see `crates/de-sensors/pawnio/README.md`). Only their read functions are called:
- AMD Zen (family 17h–1Ah): temperature from SMN `0x59800` (Tctl, with the
  known offset on older Ryzen), power from the package energy counter (MSR `0xC001029B`).
- Intel: TjMax (MSR `0x1A2`) minus package distance (`0x1B1`), power from `0x611`.

**Game FPS** (`game.fps`): the Present events of DXGI and Direct3D 9 are counted;
for programs without these (Vulkan, OpenGL) the Blit/Flip events of DxgKrnl. The
event session runs only as long as a theme shows the value, and ends 30 s afterwards.

**Weather**: from Open-Meteo (data CC BY 4.0), only as long as a theme shows weather, at most
every 15 minutes. The location comes from Windows (setting "Automatically") or from the location
search in the settings under "Sensors".
