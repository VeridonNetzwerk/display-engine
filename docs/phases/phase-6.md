# Phase 6 – Multiple displays, playlists, profiles, autostart

Status: 2026-11-29. **I sent nothing to your display.** I tested with two virtual displays at the same time (9.2" and 1.6"), without USB access.

## What works now

- **Multiple displays at the same time:**
  - Each display shows its own image, video, theme or its own playlist. Brightness and mounting orientation apply per display. In the top right you select which one you are currently editing.
  - There are now several **virtual displays** (up to 4), including the same model several times:
    tab "Devices" → "Add virtual display" → select model. Each virtual display has "Remove" there.
  - After a restart each display shows again what it showed before, including a running playlist.
- **Playlists** (library, bottom of the left column):
  - "New playlist" creates one and takes the selected tile along immediately.
  - In the playlist: click tile → "Add selected". Per entry duration with − and +
    (5 s to 24 h), order with ↑ ↓, remove with ×. Change the name directly in the field,
    "Random" shuffles the order (never the same entry twice in a row).
  - "Play" starts it on the display selected at the top. In the footer at the bottom right:
    back, pause, next, stop. The running entry is marked in the list.
  - A single image with "Display" ends the playlist on this display.
  - If a file is missing, the entry is marked in red. The previous image stays for its duration,
    then it continues.
- **Profiles** (gear → Settings):
  - "Save current state" remembers for each display the content (image or playlist)
    and the brightness.
  - "Apply" restores everything. Displays that are currently missing get their content
    as soon as they are back.
  - With a time (e.g. `19:30`, Enter) a profile is applied automatically every day. If the
    program was off at that time, nothing happens afterwards.
  - Also in the notification area: right-click → Profiles.
- **Autostart** (Settings → "Start with Windows"):
  - Creates the task "Display Engine" in the Task Scheduler: at logon, with highest
    privileges, starts in the notification area. That way there is no UAC prompt at logon.
  - Turning it off deletes exactly this task.
- **Command line controls the running program** (`de.exe`, without admin rights):

  | Command | What it does |
  |---|---|
  | `de status [--json]` | all displays with number, content, brightness |
  | `de library [--json]` | library with numbers |
  | `de put <nr, name or file> [--on <display>]` | put on a display; a new file is thereby added to the library |
  | `de light <0–100> [--on <display>]` | brightness |
  | `de playlist list` · `play <name>` · `next` · `prev` · `pause` · `resume` · `stop` | playlists |
  | `de profile list` · `apply <name>` · `save <name>` | profiles |
  | `de autostart [on\|off]` | query or toggle autostart |
  | `de open [page]` | open window |

  - `--on` takes the number from `de status`, the identifier or part of the name ("1,6").
    Without `--on`, the display selected in the window applies.
  - If the program is not running, controlling commands start it in the notification area (Windows then
    asks once via UAC). `status`, `library` and the lists start nothing.
  - Errors end with exit code 1 and a clear message, e.g. "No display matches "7".".
  - Connection: a named pipe only for your Windows user, not reachable over the network.
    The program only knows the commands above; arbitrary commands or bytes are not possible.
  - The previous commands `de show`, `de brightness` and `de play` still talk directly
    to the device and only work if the program is not running.
- **Tests:** 149 automated tests (previously 136), Clippy without warnings. New ones include:
  - playlists, profiles with times of day (also across midnight)
  - pipe back and forth
  - three virtual displays in parallel with the real backend
  - task XML for autostart
  - the translation check now also searches in subfolders

## Measurement

Release build, two virtual displays, on the 9.2" a playlist runs with changes every 5 s,
the 1.6" shows an image, each 20 s:

| State | RAM | CPU (whole PC) |
|---|---|---|
| Only tray area | 31 MB | 0.02 % |
| Window open | 42 MB | – |

- **`de put` with the program closed:** starting the program, connecting and showing the image took
  0.9 s.
- **A single command with the program running:** 50–62 ms, including the start of `de.exe`.

## Screenshots

| | |
|---|---|
| Library with an open playlist, the controls at the bottom right | ![](../screenshots/phase-6/playlist.png) |
| Devices: two virtual displays, below "Add virtual display" | ![](../screenshots/phase-6/geraete.png) |
| Settings: autostart and profiles | ![](../screenshots/phase-6/einstellungen.png) |

## Test steps for you (9.2")

Before: quit the manufacturer app, including in the tray area.

1. **Build:** `cargo build --release`.
2. **Second display:** start `display-engine.exe` → tab "Devices" → "Add virtual
   display" → "TURZX 1.6" USB" → "Add".
   **Expected:** your real 9.2" and two virtual displays appear in the list.
3. **Three displays, three contents:** top right select your real 9.2" → show an image.
   Then select the virtual 9.2" → a different image, then the 1.6" → a third one.
   **Expected:** your 9.2" keeps its image while you change the others. The footer bar
   states what the selected display shows in each case.
4. **Playlist:** library → "New playlist" → add three tiles → set each duration with −
   to 10 s → top right select your real 9.2" → "Play".
   **Expected:** your 9.2" changes the image every 10 s, the list marks the running
   entry, bottom right shows "Playlist … 1/3".
5. **Controls:** bottom right pause, then resume.
   **Expected:** pause holds the image (yellow "Paused"), resume jumps immediately to the next one.
6. **Command line without admin rights:** normal console (not "Run as administrator") in the folder
   `target\release`:
   `.\de.exe status`, then `.\de.exe playlist next --on 1`, then `.\de.exe light 30 --on 1`.
   **Expected:** the list of all displays. Then your 9.2" switches to the next image and becomes
   dimmer. **This is the most important step:** I could only test without admin rights. Please
   tell me if you get "does not run" or "access denied" here.
7. **Restart:** tray area → Quit, restart the program.
   **Expected:** the playlist keeps running on your 9.2", the virtual displays show their
   images.
8. **Profile:** gear → enter "Name, e.g. Evening" → "Save current state". Then show a single
   image on the 9.2". Then right-click the icon in the tray area →
   Profiles → "Evening".
   **Expected:** the playlist runs again, brightnesses as before.
9. **Time:** in the profile enter the next full minute at "hh:mm", press Enter. Show something
   different beforehand.
   **Expected:** at the set minute the profile switches by itself.
10. **Autostart:** gear → turn on "Start with Windows". Sign out, sign in.
    **Expected:**
    - No UAC prompt at sign-in, the icon is in the tray area, your 9.2" shows its content again.
    - In Task Scheduler the task "Display Engine" is listed.
    - Turning it off removes it again.
11. **File via command line:** `.\de.exe put C:\Path\to\an\image.png --on 1`.
    **Expected:** the image appears on the 9.2" and is then listed in the library.

## What I verified myself and what I did not

- **Verified** (release build, two virtual displays, program without admin rights):
  - Add virtual display: appears immediately and persists after restart.
  - Separate content and separate brightness per display, via the window and via `de put`/`de light`.
  - Create playlist, add entries, change times, play. It switches in time;
    Pause, Resume and Stop work in the footer bar and via `de playlist`.
  - Save and apply profile, via `de profile` and in the settings.
  - Time profile: switched by itself at the set minute. Wrong time (25:00)
    is rejected.
  - Restart: playlist and images came back.
  - `de put` while the program is closed starts it (in the test with
    `DISPLAY_ENGINE_VIRTUAL_ONLY=1`, so that it does not touch USB).
  - Error messages for unknown displays, entries and profiles.
- **Not verified:**
  - **Pipe between the program with admin rights and `de.exe` without.** The grant applies to your
    user, i.e. to both. But it was only run without admin rights on both sides
    (step 6).
  - **Autostart task:** I did not create a task on this PC, so as not to change anything on your
    system. Only the task XML (test) and the query whether the task exists were verified
    (step 10).
  - The UAC prompt when `de.exe` starts the program.
  - I did not click the profile submenu in the notification area by hand.
  - A real display together with virtual ones (steps 3–4).

