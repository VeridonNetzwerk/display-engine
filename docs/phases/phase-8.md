# Phase 8 – New layout, multiple displays, effects and custom properties

Status: 2026-11-29. **I haven't sent anything to your display.** I tested with
virtual displays (`DISPLAY_ENGINE_VIRTUAL_ONLY=1`), without USB or COM access.

## What works now

- **Layout like a wallpaper library:** small square tiles, search and filter
  at the top, playback list and buttons at the bottom, preview and properties on the right. Colors and
  controls like in SpeedScan Manager.
- **Does it fit the display?** Each tile shows an orange warning sign if the aspect ratio
  or size doesn't match the selected display. On the right it then says "Doesn't fit" with both
  sizes. Only then do "Fit", zoom and offset appear. Themes and websites adapt themselves
  and show no warning. This applies to every selected display, not just the 9.2".
- **New properties on the right:** speed (GIF and video, 25–400 %), image filters
  (grayscale, sepia, negative, warm, cool, vivid, pale) and mirroring (horizontal, vertical).
- **Editor: Simple / Advanced.** "Simple" shows only position, size and appearance of the layers.
  "Advanced" additionally shows:
  - **Effects and animation** per layer: name, fade out, opacity, rotation, animation
    (pulse, blink, rotate, ticker in four directions, wobble, float, breathe)
    with duration and strength. The preview in the editor runs along with it.
  - **Custom properties** of the theme: color, switch, slider, text. A layer can take its
    color, its text, its visibility or its opacity from them.
- **Library:** For a theme with custom properties these appear on the right under
  "Properties" and can be set per entry without changing the theme.
  "Default values" resets them.
- Format: see [detheme.md](../formats/detheme.md), sections `fx` and `properties`. Older
  themes load unchanged.
- **Video layer in themes:** A theme can now contain videos (`video` layer, the video
  is stored in the `.detheme` file). Add it in the editor via "Video"; the preview runs along with it.
- **Converter (.turtheme):** The background video is searched for and packaged: next to the
  theme file, in the folders listed in the file (local drives only), and in the folder
  `video\<size>` of the manufacturer app. Raw `.h264` files of the manufacturer app can't
  be played; then it stays with the still image, and the report says so.
- **Fonts with a cut** like "Yu Gothic Light" are now found instead of being replaced by
  Segoe UI.
- **"Made for":** Themes store which display they are made for. New themes have
  the full image memory size of the selected display. Content in exactly this size (e.g. a
  1920 × 480 video or theme at the 9.2″) counts as fitting and is shown 1:1 as in the
  manufacturer app; the part behind the frame is dropped.
- **Date formats like in the manufacturer app:** "2026-11-29" and a short English weekday
  ("Sun") are taken over from `.turtheme` files and are also available for selection in the editor.
- **Text from .turtheme like in the manufacturer app:** Text from TURZX themes is now drawn
  by Display Engine under Windows with GDI+, like the manufacturer app. Position, width and height are
  pixel-identical with the preview image that the manufacturer app stores in the file.
- **Video zoom from .turtheme:** The crop that the manufacturer app cuts out of the video
  is taken over (video layer `crop`). At "Call of the Night" the video is thus enlarged 1.16-fold,
  placed at the top left, as on the display with the manufacturer app.
- **Color correction per display** (right column, "Color" → "Color correction …"): red, green, blue,
  saturation and gamma. Values can be saved as **default for the model**; every
  display of this model without its own values then uses this default. "Reset" makes the
  display follow the default again. The correction is computed by the program before the image
  is sent. The preview in the program shows the image without correction.
  - Automatic isn't possible: For these USB displays no command is known with which they
    report their color values (unlike monitors via EDID). I don't send unknown commands.

## What I verified myself and what I did not

- **Verified:** Automated tests (format, drawing with opacity, fading out, links,
  scrolling text, checking invalid links). Screenshots in the release build: library with
  warning icon and "Does not fit", editor in "Advanced" mode with a new
  toggle property and the "Effects and animation" section of a text layer.
- **Not verified:**
  - I did not see the properties of a theme in the right column of the library. For that, a theme with properties must be saved via the file dialog
    and added; that is not possible here without mouse and focus.
  - Animations on the real 9.2".
  - Color matching on the real 9.2" (tested only with a test display in memory: the
    corrected image arrives there and is re-sent after a change).
