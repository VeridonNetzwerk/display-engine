# Installer

Status: 2026-12-01. **Nothing is sent to your display while doing this.**

## What there is

- **`crates/de-setup`:** a program that is both installer and deinstaller. Structure and
  appearance follow the SpeedScan Manager installer: own title bar with language selection
  (German, English), light/dark switch, minimize and close; on the left the navigation
  *Install*, *README* and *Support*; fixed window size.
- **Install:** target folder, checkbox for desktop shortcut, start menu and autostart.
  Then an overview of what was set up and the checkbox "Start Display Engine now".
- **Already installed:** The installer detects the existing version and offers
  *Update*, *Repair* or *Install anyway* as well as *Uninstall*.
- **Uninstall** (`uninstall.exe` in the program folder or under *Settings → Apps*):
  checkbox "Also delete settings, playlists and themes", security query, then an
  overview. Without the checkbox `%AppData%\Display Engine` is preserved.
- **If Display Engine is currently running,** the installer asks, requests the program to
  shut down via a Windows event (`Local\DisplayEngine.Beenden`) and terminates it after 10 s,
  forcibly if necessary.
- **README page:** shows the `README.md` of the project, which has been newly written for this.

## Build

```
.\tools\build-installer.ps1 [-Out dist] [-Offline]
```

Result: `dist\DisplayEngine-<Version>-Setup.exe`.

## Verified

- 13 tests in `de-setup`, including a complete run Install → Update →
  Uninstall in a test environment (files, shortcuts, registry under HKCU,
  autostart marking, keeping or deleting data).
- Interface in the test environment (`DE_SETUP_SANDBOX`, debug build only): Install, Done,
  restart with "Already installed", Uninstall with query, README, Support,
  language and design change. Images: [`docs/screenshots/installer`](../screenshots/installer).

## Unverified

- The release build with admin rights (UAC prompt), real entries under `HKLM` and
  `C:\Program Files`, autostart via Task Scheduler, and terminating the real app
  via the event.
- The setup file is not signed; SmartScreen may warn.
