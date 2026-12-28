# Phase 9 – Discover, new settings, sound in themes

As of: 2026-11-30. **I haven't sent anything new to your display.** There are no new
device commands; everything here concerns the UI, files and the PC itself.

## What works now

- **"Discover" instead of "Editor"** as the second tab: search themes from a public
  GitHub repository (search, sorting, "Only suitable for my display"), view preview
  and description, download for free with one click. Every file is checked with
  SHA-256 and the normal theme validation before it enters the library. Format
  of the list: [`docs/formats/store.md`](../formats/store.md). There is nothing to buy and no
  account.
- **The theme editor** opens via "Theme editor" at the bottom of the library and then
  appears as its own tab.
- **The playlist has been removed.** Saved playlists are discarded on load.
- **Settings redesigned**, navigation on the left as in Wallpaper Engine:
  - *General:* language as a selection list, design (dark, light, like Windows), start
    with Windows, keep running in the notification area when closing, high priority.
  - *Performance:* highest frame rate (10–60 frames/s) for videos, GIFs and animations;
    video framework (Media Foundation with or without GPU assistance).
  - *Audio:* volume, mute, "Mute when another application plays sound".
  - *Advanced:* profiles, data folder.
  - *About:* version, description, links to GitHub, error message and license, libraries
    used and privacy.
- **Sound in themes:** In the editor, below the canvas, you can insert a sound file (MP3,
  WAV, M4A, AAC, WMA, FLAC, OGG) with its own volume. It plays in a loop through the
  PC's speakers as long as the theme is shown on a display. Format:
  [`docs/formats/detheme.md`](../formats/detheme.md#ton-audio).

- **Share your own themes directly in the program:** Library → Theme → "Share via "Discover …"". Sign in with GitHub once (confirm the code in the browser), enter name, description, keywords and license, confirm the rights, upload. A dedicated server (`server/` in the theme repository) checks the account and the file (only permitted file types, content matches the extension, sizes, JSON schema, account at least 7 days old, at most 3 pending themes) and uploads them. In the server dashboard you see the preview, every image, video and every sound and all texts, and can approve, reject or block. Only approval writes the theme into the repository. The user sees the status in the same window.
- **JSON schema fixed:** Two patterns for video files were not valid regular expressions, and `gdi`, `crop` as well as three date formats were missing.

## Test assistant and colors (addendum)

- **Border image instead of ruler:** At the edge of the area the catalog reports as visible there are four colored stripes of 10 pixels each (pink, yellow, cyan, green); outside the image is white. Pink everywhere at the very outside means: the catalog is correct. If pink is missing, more is cropped (the outermost color says how much); if white is visible, the display shows more. The assistant now shows a preview of the test image at the top, so it is clear what to look for.
- **Calibrate colors by eye:** Properties → Color balance → "Calibrate …". Four test images on the display, the sliders take effect immediately: gamma (lines against a gray field), gamma per color (the same in red, green, blue), color cast at eight gray tones and saturation with dark and light steps. New is per-color gamma in the color balance (older settings read as 1.0). Cancel restores the old values. Without a measuring device this is an adjustment by eye, not a measurement; a colorimeter is not supported.
- Debug builds with `DISPLAY_ENGINE_VIRTUAL_ONLY` now run alongside the normal program (own instance lock).

## What I verified myself and what I did not

- **Verified:** Everything compiles without Clippy warnings. Automated tests for the list
  (unsafe paths, duplicate identifiers, wrong checksums are dropped) and for SHA-256.
- **Seen in the window** (release build, only virtual displays): library and "Discover"
  in light mode, settings "General" (dark and light), "Audio" and "About". "Discover" reaches
  GitHub and, as expected, reports "Server responds with 404", because the collection is missing.
- **Not verified:**
  - The collection is still empty. I therefore could not verify downloading against real files.
  - I only tested sharing against a local test server with a simulated GitHub: uploading from the
    program, error messages, list of one's own submissions, dashboard, release (commit content),
    reject, lock. Not verified: real GitHub sign-in via code, saving in the Windows credential
    manager, the real server behind HTTPS, and a real commit into the repository.
  - I did not listen to audio playback, and I did not test "Mute when another application plays
    audio" with another application.
  - I did not compare "Media Foundation (hardware)" with a graphics card.
  - I only viewed the border image and calibration on the virtual display, not on your
    TURZX 9.2". Whether the fine lines of the gamma image come through cleanly on the real panel
    (videos are sent as JPEG, still images are not) is unverified.

