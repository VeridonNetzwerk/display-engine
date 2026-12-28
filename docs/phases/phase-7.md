# Phase 7 – More displays, test assistant, help, more theme formats

Status: 2026-11-29. **I sent nothing to your display.** I tested with
virtual displays (`DISPLAY_ENGINE_VIRTUAL_ONLY=1`), without USB or COM access.

## What works now

- **Drivers for additional displays – all unverified.** Written based on the sources from
  turing-smart-screen-python and thermalright-trcc-linux (both GPL-3.0). No code was
  taken over. Not a single one of these devices was connected here.

  | Model | Connection | Detection |
  |---|---|---|
  | Turing Smart Screen 3.5" (Rev. A) | COM port | 1A86:5722, serial number `USB35INCHIPSV2` |
  | XuanFang 3.5" (Rev. B) | COM port | 1A86:5722, serial number `2017-2-25` |
  | Turing 2.1" / 5" / 8.8" (Rev. C) | COM port | Serial number `CT21INCH`, `USB7INCH`, `CT88INCH` |
  | Kipye Qiye 3.5" (Rev. D) | COM port | 454D:4E41 |
  | WeAct Studio 3.5" and 0.96" | COM port | 1A86:FE0C, serial number `AB…` or `AD…` |
  | Thermalright Grand Vision 480 × 480 | USB | 87AD:70DB |

  - Only image, orientation and brightness are sent, using fixed commands from the sources.
    There are no firmware, memory or unknown commands.
  - Unverified models are described by Display Engine only when you agree (as before).
  - Serial only works inside the program. `de show` and the other direct commands remain TURZX.
  - `de devices` now also lists COM ports with a matching identifier.
- **Deliberately not implemented**, because the sources are insufficient for it or it would be risky:
  - Thermalright via mass storage commands (87CD:70DB, 0402:3922).
  - Thermalright HID 0416:5302 (size only known after the handshake), 0418:5303/5304,
    0416:5406, 0416:5408/5409 (the sources contradict each other on the endpoints).
  - BeadaPanel (no source).
  - Turing devices with USB identifier 1CBE already run via the TURZX driver.
  - Rev. C devices that are already "awake" when searching appear as unknown.
- **Test assistant** (tab "Devices" → "Test assistant" on every display):
  - Three steps: color image, ruler image, brightness dark/bright. At each step you choose
    what you see. Takes about a minute.
  - Afterwards the display shows again what it showed before, including a running playlist.
    The brightness is reset.
  - At the end a report with model, USB identifier, firmware and your answers. No
    serial number, no username, no paths. "Save report" writes a `.md` and a
    `.json` file under `Documents\Display Engine\Reports`.
  - "Report on GitHub" opens a pre-filled report in the browser; you have to submit it
    yourself. The target is github.com/VeridonNetzwerk/display-engine.
- **Tour:** On first start, five short hints (Welcome, Library, Displays,
  Editor and Converter, Devices). It switches the tabs along the way. Later again via the
  question mark at the top right → "Start tour".
- **Help:** Question mark at the top right. Eight topics: First steps, Library, Displays,
  Playlists and Profiles, Editor, Converter, Devices and Security, Command line. German and
  English.
- **Converter reads two new formats:**
  - libre-panel `theme.json` (file or folder).
  - Bezel `.bezeltheme` (zip) or its `theme.json`.
  - All 138 example themes from libre-panel and all 6 from Bezel can be read. What gets
    converted and what is lost: [import.md](../formats/import.md).
  - Much is lost with libre-panel, because its themes often consist of special elements
    (modules, weather, media, game reports) that Display Engine does not have. The report says
    this for each element.
- **Tests:** 168 automatic tests (previously 149), Clippy without warnings. New ones include:
  - Commands of the serial drivers against the sources; wrong size, missing response and
    brightness over 100 are rejected
  - Assignment of COM ports to models via serial number
  - Report of the test assistant (Markdown, GitHub address, no serial number)
  - Import of libre-panel and Bezel, zip with `../` names, paths outside the theme folder

## Screenshots

| | |
|---|---|
| Tour on first start | ![](../screenshots/phase-7/rundgang.png) |
| Tour, last step: devices with "Test Assistant" | ![](../screenshots/phase-7/rundgang-geraete.png) |
| Test Assistant, first step | ![](../screenshots/phase-7/testassistent-frage.png) |
| Test Assistant, result | ![](../screenshots/phase-7/testassistent-ergebnis.png) |
| Help | ![](../screenshots/phase-7/hilfe.png) |

## Test steps for you (9.2")

Before: close the manufacturer app, including in the notification area.

1. **Build:** `cargo build --release`.
2. **Tour:** In `%APPDATA%\Display Engine\settings.toml` there is no `tour_done` yet,
   so it comes up by itself on the next start. Start `display-engine.exe`.
   **Expected:** At the bottom in the middle "Welcome to Display Engine 1/5". "Next" switches
   through to "Devices 5/5" and changes the tabs along the way. "Let's go" closes it. On the next start
   it does not come back.
3. **Test Assistant on the real display:** "Devices" tab → for your TURZX 9.2" (not the
   virtual one) "Test Assistant" → "Start test".
   **Expected:** Your 9.2" shows the color image. Choose what you see, then "Next".
4. **Ruler:** **Expected:** Your 9.2" shows the ruler image. Choose what you see. If something
   is missing, note the number at which the image stops.
5. **Brightness:** Switch between "Dark" and "Bright" a few times.
   **Expected:** The display becomes noticeably darker and brighter. Choose the answer → "Done".
6. **Back:** **Expected:** Your 9.2" again shows what was running before (also a playlist), with
   the old brightness. The overview shows "3 / 3" if everything matched.
7. **Report:** Type a note → "Save report" → "Open folder".
   **Expected:** Two files `geraetetest-turzx-9.2-usb-….md` and `.json`. Neither contains
   a serial number and no user name. Then "Report on GitHub".
   **Expected:** The browser opens a new issue in the project with the report. If everything
   was "3 / 3", I will record the 9.2" as confirmed afterwards.
8. **Help:** Question mark at the top right → click each topic once → in the gear at the top right
   set the language to English → open Help again.
   **Expected:** All texts there, translated into English.
9. **Optional – libre-panel theme:** If you have a theme from libre-panel: "Converter" tab
   → "Open" → its `theme.json`.
   **Expected:** Preview and report. What is missing is listed as "lost" with a reason.

## What I verified myself and what I did not

- **Verified** (release build, virtual displays):
  - Walkthrough of all five steps and completion.
  - Test assistant on the virtual 9,2": all three steps, result "3 / 3". Afterwards the
    playlist continued running on the virtual display.
  - Open help.
  - Import of all example themes from libre-panel (138) and Bezel (6) via test.
  - The serial drivers and the Thermalright driver only with simulated responses in the
    test, not on devices.
- **Not verified:**
  - **All new drivers** (Turing Rev. A–D, WeAct, Thermalright). There is no such device
    here and no COM port. Even the COM port search itself only ran without any hits.
  - I did not click "Save report", so that nothing ends up in your Documents folder.
    Saving works with the same function as in the test.
  - I did not click "Report on GitHub" (it opens your browser). The address was
    verified via test.
  - The test assistant on the real 9,2" (steps 3–7).
  - The converter tab with a libre-panel or Bezel theme by hand (the file dialog
    needs mouse and focus). The import itself is verified via test.
