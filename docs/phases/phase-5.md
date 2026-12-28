# Phase 5 – Converter for foreign themes

Status: 2026-11-29. **Nothing was sent to your display.** Everything ran against the virtual
display.

## What works now

- **New tab "Converter":**
  - "Open theme file …" accepts `.turtheme` (TURZX), old 3.5″ `.data` (TURZX) and
    `theme.yaml` (turing-smart-screen-python).
  - On the left there is a preview with sample values, format and size. On the right is the
    **report**: for every element "carried over", "approximated" or "lost", each with a reason.
    Clicking on one of the three numbers filters the list.
  - **Show on display** saves the result as `.detheme` in
    `Documents\Display Engine\Themes`, adds it to the library and displays it.
    **Save** and **In editor** also save first.
  - **Export as Turing theme:** The theme in the editor (otherwise the one selected in the library)
    is written as a folder with `theme.yaml`, `background.png` and `preview.png`. Afterwards
    a window shows the report.
  - A theme file as start argument (`display-engine.exe theme.yaml`, i.e. also "Open with")
    opens the converter directly.
- **Command line:**
  - `de theme import <file> --out x.detheme [--preview x.png] [--english]`
  - `de theme export-turing <theme.detheme> --out folder [--english]`
  - Both output the report.
- **Honest report:** What Display Engine cannot do is listed as "lost", for example
  CPU temperature, weather, path animations or images outside the theme folder. What is only
  roughly equivalent is listed as "approximated", for example substitute fonts, other
  units or text background boxes.
- **Formats read directly, without foreign code:**
  - `.turtheme` and `.data` are .NET BinaryFormatter files. Display Engine reads them with its
    own, limited reader. It **executes nothing**, knows only a fixed list of classes and
    rejects everything else. The limits are 64 MB file, 200 000 objects and 48 levels of
    depth.
  - `theme.yaml` is read by a YAML parser without extra features. Images and fonts are only loaded
    from the theme folder (and the `fonts` folder of Turing); paths with `..` going outside are
    blocked.
  - What is converted how: [docs/formats/import.md](../formats/import.md).
- **Improved along the way:**
  - New number formats for sensor values: only MB, only GB, GHz, KB/s and MB/s. They are also
    selectable in the editor.
  - Chinese, Japanese and Korean characters as well as symbols now appear even
    when the selected font does not have them. The program then takes them character by character from
    Microsoft YaHei, Yu Gothic, Malgun Gothic or Segoe UI Symbol/Emoji.
  - Windows fonts in `.ttc` files (for example Microsoft YaHei) are now found.
- **Tests:** 136 automatic tests (previously 125), Clippy without warnings. In addition there is a test
  that reads real sample themes when you give it a folder (`DE_SAMPLES`).

## What I verified with real files

- **73 `theme.yaml`** files from turing-smart-screen-python: all could be converted. I compared
  the previews with the `preview.png` of the themes on a sample basis; positions, rings,
  bars and texts match.
- **9 old `.data`** files from TurzxOpenSource: all could be converted and look similar to the
  manufacturer previews.
- **`.turtheme`: only with self-built test files** following the format description. I did not
  have a real `.turtheme` file (the folders I had contained only unpacked images). **This is
  unverified.** Please try a real file (step 4).
- **Turing export:** The generated `theme.yaml` is valid YAML, and Display Engine reads it back
  in (round trip, with test). **I did not open it in the Turing program itself**, because that
  would have required a Python installation with admin rights.

## Screenshot

The custom theme "Systemmonitor", exported as a Turing theme and opened again in the converter.
This shows in the report what a trip to Turing and back costs. Images from third-party themes
are deliberately not in the repository.

![](../screenshots/phase-5/converter.png)

## Test steps for you (9.2")

Before: quit the manufacturer app, including in the notification area.

1. **Build:** `cargo build --release`.
2. **Open the converter:** start `display-engine.exe` → tab "Converter".
   **Expected:** "Nothing opened yet" on the right, the export card at the bottom left.
3. **Turing theme:** "Open theme file …" → a `theme.yaml` from
   turing-smart-screen-python, for example `res\themes\LandscapeEarth\theme.yaml`.
   **Expected:**
   - Preview like the `preview.png` of the theme.
   - Report with 7 carried over, 3 approximated and 2 lost (CPU temperature, RGB light).
4. **Real `.turtheme`** (if you have one, for example exported from the TURZX app):
   open it.
   **Expected:** Preview similar to the one in the TURZX app. **Please tell me what looks
   different or whether an error message appears.** I then need the exact text of the red box.
5. **On your display:** "Show on display".
   **Expected:** Your 9.2" shows the converted theme with real values. In the converter it says
   in green "Saved in the library as …". A 480×320 theme is displayed fitted in the center.
6. **Edit:** "In the editor".
   **Expected:** The editor shows the theme, all layers can be selected individually.
7. **Filter:** in the report click the red number "lost", then click again.
   **Expected:** first only the lost elements, then all again.
8. **Export:** Library → select theme "Systemmonitor" → Converter → "Choose folder and
   export …" → choose an empty folder.
   **Expected:** A window with the report. The folder contains `Systemmonitor\theme.yaml` with
   `background.png` and `preview.png`.
9. **Broken file:** rename any other file to `.turtheme` and open it.
   **Expected:** a red box with "… could not be converted: …", no crash.
10. **Command line:** `target\release\de.exe theme import <path to theme.yaml> --out test.detheme`.
    **Expected:** the same report as text and "Saved: ….detheme".

## What I have tested myself and what I have not

- **Tested:**
  - All 82 real sample files via test and preview image.
  - In the program (release build, virtual display): opening via start argument, preview, report
    and "Show on display". Saved, in the library and on the virtual 9.2"
    displayed.
  - Rejected are: foreign .NET classes, truncated files, non-BinaryFormatter files
    and image paths to the outside (all with tests).
- **Not tested:**
  - Real `.turtheme` files (see above).
  - Export in the Turing program.
  - Not clicked through by hand in the program: the Windows dialogs for opening and for the
    export folder, "Save" and "In the editor" from the converter. The logic behind them is the same
    as for "Show on display".
