# Phase 3 – Animated Content

As of: 2026-11-29. The Display Engine now plays GIFs, videos and slideshows and, optionally,
lays a transparent image over them. **I sent nothing to your display.** Everything below ran
against the virtual display.

Part 2 (further below) brings websites, your own HTML files and mirroring of program windows.

## What works now

- **Animated GIFs.** They loop and honor the frame times from the file.
  A frame time of 0 ms is played as 100 ms, as in browsers.
- **Videos** (MP4, M4V, MOV, WMV, AVI, MKV):
  - Playback uses the decoder built into Windows, without additional software.
  - Videos loop, audio is not read.
  - Whether a file plays depends on the codec inside it. H.264 always works.
- **Slideshow from folder:**
  - The images of a folder run one after another, with 2–120 s per image.
  - Broken images are skipped.
- **Foreground:**
  - Every entry can get a transparent PNG, for example a frame, a logo or a bar.
  - It lies over the image, GIF, video or slideshow.
  - The Display Engine composites both itself and sends a finished image. There is no new device command for this.
- **How images reach your 9.2":**
  - Every animation frame goes as JPEG with command 101, exactly like large still images in Phase 1.
  - An unverified video command is not used.
  - Before the first JPEG the upper layer is cleared once with a transparent PNG (102).
  - A still image afterwards goes as PNG again.
- **Pacing:**
  - If sending can't keep up, the Display Engine skips frames instead of queuing them up.
  - Decoding and fitting run in their own thread, concurrently with sending.
- **Unplugging and replugging:** The animation pauses and continues after replugging.
- **Broken file:** The animation stops with the notice "Animation paused at …".
- **Library:**
  - "Add files" takes images, GIFs and videos.
  - "Add folder" takes everything suitable from a folder.
  - "Slideshow from folder" creates a folder as a slideshow.
  - The tiles show a GIF / VIDEO / SLIDESHOW badge.
  - New filter "Type": All, Images or Animated.
- **Right column:**
  - New card "Layers" with the foreground and, for slideshows, the time per image.
  - The column scrolls, "Display" always stays visible.
  - The preview shows the first frame for animated content.
- **On startup** a GIF, video or slideshow that was last on the display starts again.
- **Command line:**
  - `de play datei.mp4` and `de play datei.gif` play directly on the real display.
  - Every 10 s the achieved frame rate is shown.
  - `de bench` now also takes GIFs and videos.
- **Tests:** 85 automated tests (previously 63), Clippy without warnings.
  - One test writes its own small video with the Windows encoder.
  - It reads it back and checks colors, frame time and looping.

## Measurement

Release build, virtual display (without JPEG and without USB), window open or info area only,
each 20 s. I generated the test videos myself; they only show color areas.

| Content | Window open | Info area only |
|---|---|---|
| GIF 960×240, 16 frames/s | 36 MB, 0.9 % | 27 MB, 0.9 % |
| Slideshow | 35 MB, 0.01 % | 25 MB, 0.01 % |
| Video 1280×720, 30 frames/s | 126 MB, 3.2 % | 117 MB, 3.6 % |
| Video 1920×1080, 30 frames/s | 228 MB, 4.4 % | 218 MB, 5.1 % |

Achievable frame rate without USB (decoding + scaling + JPEG, 9.2" landscape):
GIF 75, 720p 73, 1080p 60 frames/s. How many frames per second your display accepts over USB
is **unverified**. That is shown in step 4 below.

**Honest about memory:**
- Videos need a lot of RAM, and that grows with the resolution of the video (240p: 22 MB, 480p: 51 MB,
  720p: 93 MB, 1080p: 191 MB in the pure playback test).
- Windows' own H.264 decoder accounts for almost all of that.
- I tried a different output format and fewer decoder threads. Neither changes anything,
  because Windows no longer accepts the thread count afterwards.
- At 1080p the display engine is therefore above the target of 150 MB.
- **For the small displays 720p is perfectly sufficient.** The 9.2" only shows 1920×462 anyway.
- Playing downscaled videos via Windows (or a custom decoder) is on the list.

## Screenshots

| | |
|---|---|
| Video selected, with foreground "Rahmen.png" (bar and frame over the video) | ![](../screenshots/phase-3/video.png) |
| Slideshow selected: time per image, foreground, DIASHOW badge | ![](../screenshots/phase-3/diashow.png) |
| English, GIF on the display | ![](../screenshots/phase-3/englisch.png) |

All images, the GIF, the frame and the test videos are self-generated.

## Test steps for you (9.2")

Beforehand: quit the manufacturer app, including in the notification area.

1. **Build:** `cargo build --release`, then start `target\release\display-engine.exe`.
   **Expected:** On the left under "Add" there are three buttons, including "Slideshow from folder".
2. **GIF:** "Add files" → select an animated GIF → click the tile → "Display".
   **Expected:**
   - The GIF loops on the display.
   - The tile has the GIF badge.
   - At the bottom it says "Shown on TURZX 9.2" USB".
3. **Video:** "Add files" → select an MP4 (preferably 720p or 1080p) → "Display".
   **Expected:** The video loops on the display.
   Please tell me whether it looks smooth or stutters.
4. **Measure image rate:** Quit the window completely (notification area → Quit). Then in a console:
   `target\release\de.exe play <your-video.mp4>`
   **Expected:** The video runs, and every 10 s "… images/s" is shown.
   **Please send me the number.** It shows how fast your display accepts JPEGs.
   Quit with Ctrl+C.
5. **Slideshow:** "Slideshow from folder" → select a folder with photos → set "Per image" on the right to
   about 5 s → "Display".
   **Expected:** Every 5 s the next photo appears.
   Changing the time takes effect from the next "Display".
6. **Foreground:** select an image or video → under "Foreground" choose "Select …" → select a PNG with
   transparent areas → "Display".
   **Expected:**
   - The preview shows the PNG above the content.
   - On the display it also lies above it, and for videos on every frame.
   - The ✕ next to it removes the foreground again.
7. **Unplug during the video:** pull the USB cable, wait a few seconds, plug it back in.
   **Expected:** After 2–4 s the video continues.
8. **Back to a still image:** click a normal photo → "Display".
   **Expected:** The video stops and the photo is shown.
   Please pay attention to whether remnants of the video remain visible.
9. **Close the window** (X) while a video is running.
   **Expected:** The video keeps running on the display.
10. **Restart:** notification area → Quit, then restart.
    **Expected:** The last shown video or GIF runs again shortly after startup.
11. **Filter:** on the left under "Type" choose "Moving".
    **Expected:** Only GIFs, videos and slideshows remain visible.

If something is different, a photo or screenshot and the step number are enough.

## What I checked myself and what I did not

- **Checked:**
  - GIF, video and slideshow run on the virtual display.
  - The foreground is composited.
  - I checked the window in all three cases via screenshot, in German and English.
  - Engine logic with tests: clock, skipping, pause without connection, reconnecting, broken file, no opening of unverified devices.
  - The TURZX driver sends animation images as 101 and empties the upper layer once beforehand (test with a simulated device).
- **Not checked:**
  - I did not click through the window. The selection came from the saved setting.
  - Frame rate, smoothness and behaviour on the real 9.2" are your steps above.
  - I did not test videos with other codecs (HEVC, VP9 …). Whether they work depends on the extensions in your Windows.

---

# Part 2 – Web pages and program windows

Status: 2026-11-29. **I also did not send anything to your display here.**

## What works now

- **Add web page:**
  - Links under "Add" open a dialog. There you enter an address (`wetter.example`
    is enough, Display Engine adds `https://` itself) or pick a file on your PC with "Choose HTML file …".
  - The page is loaded invisibly in exactly the size your display shows. Clocks,
    dashboards and your own HTML scenes therefore run with their real motion.
  - Rendering is done with Microsoft Edge WebView2, which is already included in Windows 11.
  - **Without admin rights:** web pages run foreign JavaScript. If Display Engine runs with
    admin rights (the normal case), it therefore starts the browser in a separate
    helper process with your normal rights. It is started via the Windows Explorer.
    The images come back over a named pipe that only you, SYSTEM and administrators
    may open. The helper ends as soon as no web page is running anymore, even if Display Engine
    crashes (both checked).
  - Only the address is saved. Cookies and cache are in a separate folder of
    Display Engine (`%LOCALAPPDATA%\Display Engine\WebView2`), separate from your browser.
- **Mirror window:**
  - The dialog lists the open program windows with title and program name. A click creates
    the window as an entry.
  - The content is transferred continuously, even if the window is covered.
  - If it is minimized, the last image stays.
  - If the program is restarted, Display Engine finds the window again: first by
    program and title, then only by program.
  - If it is closed, playback holds with the note "Window … is not open".
- **Images per second:** For web pages and windows there is a slider in the "Layers" card
  from 1–30 images/s. The default is 5, which saves CPU and is enough for clocks and displays.
- **Foreground** and **Fit** (fill, zoom, offset) also apply to web pages and windows.
- **Tiles:**
  - Badges WEB and WINDOW, both count as "Moving" in the filter.
  - Window tiles show a current image of the window.
  - Web pages show a calm gradient, because a browser per tile would cost too much memory.
  - Local HTML files are named like the file, web pages like the address without `https://www.`.
- **Memory is freed again:** If you show something else, Display Engine terminates the browser
  completely (checked: afterwards 0 WebView2 processes).
- **Tests:** 93 automatic tests (previously 85), Clippy without warnings.
  - Three tests check the helper's pipe protocol, also against oversized or broken messages.
  - One test renders its own green HTML page via WebView2 and checks the color.
  - One test takes a photo of its own test window.

## Measurement

Release build, virtual display, window open, 20 s, 5 images/s.

| Content | Display Engine | with browser helper processes | CPU total |
|---|---|---|---|
| Web page (own HTML clock) | 26 MB | 216 MB | 3.1 % |
| Web page via the helper | 26 MB + 5 MB helper | 221 MB | 3.2 % |
| Mirror window (editor) | 36 MB | – | 0.3 % |

**Honest about memory:**
- A web page starts six WebView2 processes (plus the small helper).
- At 221 MB this is below the target of 250 MB for web pages from the design. Together they need about 190 MB.
- This is the price of a real browser.
- It only applies while a web page is running.
- For simple displays (clock, sensors) Phase 4 brings the own theme editor. It needs no browser.

## Screenshots

| | |
|---|---|
| Own HTML clock on the virtual display, to the right the slider "images/s" | ![](../screenshots/phase-3/webseite.png) |
| Dialog "Add web page" | ![](../screenshots/phase-3/webseite-dialog.png) |

There is deliberately no screenshot of the "Mirror window" dialog, because it shows the titles of
actually open windows.

## Test steps for you (9.2")

Before: quit the manufacturer app, also in the notification area.

1. **Build and start** as in part 1.
   **Expected:** Under "Add" there are now five buttons, including "Add web page"
   and "Mirror window".
2. **Web page:** "Add web page" → type in a page you would like to have on the display
   (e.g. a clock or weather page) → Enter → "Display".
   **Expected:**
   - The tile has the WEB badge.
   - After 1–3 s the page appears on the display and moves, if it has motion.
3. **HTML file:** "Add web page" → "Choose HTML file …" → choose an .html file → "Display".
   **Expected:** The file runs as in step 2. The tile is named like the file.
4. **images/s:** for the web page set "images/s" on the right to 15 → "Display".
   **Expected:** Motion looks smoother.
   Please tell me whether 5 is enough for you or whether you want more than the default.
5. **Window:** open a program, e.g. the editor → in Display Engine "Mirror window" →
   click the window in the list → "Display".
   **Expected:** The window content appears on the display. If you type in the editor, you see it
   there after a few hundredths of a second.
6. **Covered and minimized:** push another window over the mirrored one, then minimize the
   mirrored one.
   **Expected:** When covered it keeps running. When minimized the last image stays.
7. **Close window:** close the mirrored program.
   **Expected:** Display Engine reports "Animation paused at …" with the note that the
   window is not open. The last image stays on the display.
8. **Back to still image:** a photo → "Display".
   **Expected:** The photo stands still, the web page or the window no longer runs.
9. **Browser without admin rights:** display a web page again. Then Task Manager → "Details" →
   right-click a column header → "Select columns" → tick "With elevated rights".
   **Expected:**
   - Two rows `display-engine.exe`: one with "Yes" (the program) and one with "No" (the helper).
   - All `msedgewebview2.exe` from Display Engine are set to "No".
   - After switching to a photo the "No" row of `display-engine.exe` is gone.

## What I verified myself and what I did not

- **Verified:**
  - Website added via the dialog, with keyboard and Enter. Entry, selection and preview
    are correct.
  - Switching to an image terminates the browser.
  - Window of a real program (editor) mirrored, preview and tile are correct.
  - Website and window run on the virtual display, measurement see above.
- **Not verified:**
  - I did not click the window dialog, only the same logic via the saved library.
  - I did not load pages from the internet, only my own local HTML files.
  - Games in fullscreen and windows with copy protection (e. g. streaming videos) may stay black.
    That is a limit of Windows.
  - How it looks on the real 9.2" is your steps above.
  - I started the helper only from a display engine **without** admin rights, forced with
    `DISPLAY_ENGINE_WEB_HELPER=1`. Starting via Explorer, images via the pipe and
    terminating I verified this way. With real admin rights it shows step 9.
  - Found while testing: The Claude app is installed as an app package. Programs that I build under
    `AppData\Local` are therefore not visible to Explorer. For checking, a copy was placed in the
    temp folder. For you this does not apply.
  - Websites and windows are not yet available in the command line `de`.
