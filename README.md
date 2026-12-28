<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-night.png">
  <img alt="Display Engine" src="docs/assets/readme-banner.png" width="540">
</picture>
</p>

<h3 align="center">Your PC has a small screen. Show it what you want.</h3>

<p align="center">
  Images, videos and live themes with sensor values for the small USB displays in your PC.<br>
  For Windows, open source and no account needed.
</p>

<p align="center">
  <a href="https://github.com/VeridonNetzwerk/display-engine/releases"><img alt="Download Display Engine" src="https://img.shields.io/badge/Download-for_Windows-e8862f?style=for-the-badge&logo=windows&logoColor=white"></a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/github/license/VeridonNetzwerk/display-engine?style=flat-square&color=e8862f&label=License"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/VeridonNetzwerk/display-engine?style=flat-square&color=121418&label=Stars"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/issues"><img alt="Open issues" src="https://img.shields.io/github/issues/VeridonNetzwerk/display-engine?style=flat-square&color=5d6b78&label=Issues"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/commits/main"><img alt="Last commit" src="https://img.shields.io/github/last-commit/VeridonNetzwerk/display-engine?style=flat-square&color=5d6b78&label=Last%20Commit"></a>
</p>

<p align="center">
  <a href="#themes">Themes</a> &nbsp;·&nbsp;
  <a href="#features">Features</a> &nbsp;·&nbsp;
  <a href="#displays">Displays</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick Start</a> &nbsp;·&nbsp;
  <a href="#build-from-source">Build from source</a> &nbsp;·&nbsp;
  <a href="#help-and-reporting-issues">Help</a>
</p>

> **Status:** early version. So far only the TURZX 9.2″ over USB has been tested. More in
> [Displays](#displays).

## Themes

<p align="center"><img alt="Ten themes from the collection: Life and Death, Bonsai, Gauges, Headphone Beat, Frost Blade, Silhouette Drift, Zero Two and more" src="docs/assets/screens/themes.webp"></p>

## Features

<img alt="Library with themes, preview of the selected theme on the right" src="docs/assets/screens/library.webp">

### Everything with one click on the display

Images, GIFs, videos, slideshows, websites, mirrored windows and themes are collected in
your library. Brightness, colour, filters and mirroring are set separately for each entry.

<table>
<tr>
<td width="50%" valign="top">
<img alt="Discover: public theme collection" src="docs/assets/screens/discover.webp">
<h3>Discover new themes</h3>
<p>Browse the public collection for free and filter by your display size.</p>
<p>You see every theme before loading it, and you can share your own.</p>
</td>
<td width="50%" valign="top">
<img alt="Theme editor with layers and properties" src="docs/assets/screens/editor.webp">
<h3>Make your own</h3>
<p>Text, images, bars, clocks, sensor values, music player and equalizer. Plus rain, snow,</p>
<p>leaves, keyframe animations and 3D objects, optionally live on the display.</p>
</td>
</tr>
<tr>
<td valign="top">
<img alt="Device page with the connected display" src="docs/assets/screens/devices.webp">
<h3>Keep an eye on your displays</h3>
<p>Several displays each show their own content. A test assistant checks edges, colours</p>
<p>and rotation.</p>
</td>
<td valign="top">
<img alt="Settings" src="docs/assets/screens/settings.webp">
<h3>Runs quietly in the background</h3>
<p>Optionally Display Engine starts with Windows invisibly in the notification area. When you</p>
<p>close the window, it frees up its memory.</p>
</td>
</tr>
</table>

### Also

- **Live values:** CPU with temperature and power, GPU, memory, drives,
  network, game FPS, weather and time.
- **Converter:** take over themes from TURZX, Turing Smart Screen, libre-panel and Bezel.
  Before saving you see what is taken over and what is lost.
- **Profiles and routines:** a different look after a certain time or while a game is running.
- **Command line** for everything important.
- **14 languages**, light and dark.

## Displays

| Display | Status |
|---|---|
| AISHICHEN | unsupported |
| Ajazz | unsupported |
| ASUS | unsupported |
| Cooler Master | unsupported |
| Corsair | untested |
| darkFlash | unsupported |
| DeepCool | unsupported |
| Gigabyte | unsupported |
| HYTE | unsupported |
| ID-Cooling | unsupported |
| Jonsbo | unsupported |
| Jungle Leopard | unsupported |
| Kipye | unsupported |
| Lian Li | untested |
| LovingCool | unsupported |
| MSI | unsupported |
| NZXT | unsupported |
| Ocypus | unsupported |
| PCCooler | unsupported |
| RAIDMAX | unsupported |
| ROADOM | unsupported |
| Thermalright | untested |
| Thermaltake | unsupported |
| TRYX | unsupported |
| Turing Smart Screen and identical models | untested |
| TURZX | 9.2″ tested, other sizes untested |
| Valkyrie | unsupported |
| VSDISPLAY | unsupported |
| Waveshare | unsupported |
| WeAct Studio | unsupported |
| WeAct | untested |
| WOWNOVA | unsupported |
| XuanFang | unsupported |
| ZHAOCAILIN | unsupported |

[Full list of every model](docs/displays.md). Untested means: the driver is written, but it hasn't
run on a real device yet. Close L-Connect or iCUE first. If your display is untested, the app asks
you once whether everything looks right.

Display Engine only sends commands whose effect is known: image, brightness, rotation.
Firmware or memory commands are never sent. Untested devices are only described when you agree.

## Requirements

<table>
<tr>
<td width="210" align="center"><img alt="Windows 11" src="https://img.shields.io/badge/Windows_11-0078d4?style=for-the-badge&logo=windows&logoColor=white"></td>
<td><b>64-bit.</b> Windows 10 should work, but is untested.</td>
</tr>
<tr>
<td width="210" align="center"><img alt="Administrator" src="https://img.shields.io/badge/Administrator-e8862f?style=for-the-badge"></td>
<td>Windows only hands out CPU temperature and power this way.</td>
</tr>
<tr>
<td width="210" align="center"><img alt="PawnIO" src="https://img.shields.io/badge/PawnIO-121418?style=for-the-badge"></td>
<td>Driver for the CPU values. The installer sets it up.</td>
</tr>
<tr>
<td width="210" align="center"><img alt="WebView2" src="https://img.shields.io/badge/WebView2-0f7c5a?style=for-the-badge&logo=microsoftedge&logoColor=white"></td>
<td>For websites on the display. Already part of Windows 11.</td>
</tr>
<tr>
<td width="210" align="center"><img alt="USB display" src="https://img.shields.io/badge/USB_display-5d6b78?style=for-the-badge&logo=usb&logoColor=white"></td>
<td>A <a href="#displays">supported one</a>. Without it you can still build and preview themes.</td>
</tr>
</table>

## Quick Start

<table>
<tr>
<td width="25%" valign="top" align="center">
<h3>1 · Download</h3>
<p>Get <code>DisplayEngine-&lt;Version&gt;-Setup.exe</code> from <a href="https://github.com/VeridonNetzwerk/display-engine/releases">Releases</a>.</p>
</td>
<td width="25%" valign="top" align="center">
<h3>2 · Start</h3>
<p>Confirm the Windows prompt. The file isn't signed: on a SmartScreen warning pick <b>More info</b>, then <b>Run anyway</b>.</p>
</td>
<td width="25%" valign="top" align="center">
<h3>3 · Install</h3>
<p>Choose folder, shortcuts and autostart, then click <b>Install</b>.</p>
</td>
<td width="25%" valign="top" align="center">
<h3>4 · Enjoy</h3>
<p>Display Engine starts and shows you around in a short tour.</p>
</td>
</tr>
</table>

<details>
<summary><b>Driver, updates and uninstalling</b></summary>

- The installer also sets up **PawnIO** (official, signed setup from [pawnio.eu](https://pawnio.eu),
  GPL-2.0-or-later, [source](https://github.com/namazso/PawnIO)). Display Engine only reads the
  CPU's temperature and energy counter with it. An existing PawnIO stays unchanged.
- A newer version installs over the old one; your settings stay.
- Remove it under *Settings → Apps* or with `uninstall.exe`. You choose whether your settings go
  too. PawnIO stays, because other programs use it; it has its own entry under *Settings → Apps*.
</details>

<details>
<summary><b>Where the data is stored</b></summary>

| What | Location |
|---|---|
| Program | `C:\Program Files\Display Engine` (or your target folder) |
| Settings, profiles, themes | `%AppData%\Display Engine` |
| Cache of the web view | `%LocalAppData%\Display Engine\WebView2` |

The settings folder can be moved using the environment variable `DISPLAY_ENGINE_CONFIG_DIR`.
</details>

<details>
<summary><b>Command line</b></summary>

```
de devices                 connected displays (read-only)
de status                  what is running where right now
de library                 library with numbers
de put 3 --on 1            entry 3 on display 1
de light 60                brightness 60 %
de profile apply Gaming    apply profile
de autostart on            start with Windows
de sensors --watch         all sensors live
```

`de --help` shows all commands.
</details>

## Build from source

Display Engine is written in Rust, the window is built with Slint. You can build all of it
yourself, without any account or key.

<table>
<tr>
<td width="50%" valign="top">
<h3>What you need</h3>
<a href="https://rustup.rs">Rust</a> (<code>rust-toolchain.toml</code> picks the version) and the Visual Studio Build Tools with <b>Desktop development with C++</b>.
</td>
<td width="50%" valign="top">
<h3>What you get</h3>
<code>display-engine.exe</code> (the app) and <code>de.exe</code> (the command line) in <code>target\release</code>.
</td>
</tr>
</table>

**Build it**

```powershell
git clone https://github.com/VeridonNetzwerk/display-engine.git
cd display-engine
cargo build --release
```

**Test it**

```powershell
cargo test
```

**Make the installer** (lands in `dist\`, PawnIO is only packed if size, SHA-256 and signature match)

```powershell
.\tools\build-installer.ps1
```

<details>
<summary><b>How the code is laid out</b></summary>

| Folder in `crates` | What it does |
|---|---|
| `de-ui` | window, tray icon, translations |
| `de-devices` | display catalog and drivers |
| `de-render` | composes the picture |
| `de-theme` | the `.detheme` format: load, check, draw |
| `de-media` | GIF, video, slideshow |
| `de-sensors` | CPU, memory, GPU, network, drives |
| `de-convert` | imports other theme formats |
| `de-core` | settings, library, profiles |
| `display-engine` | the command line `de` |
| `de-setup` | installer and uninstaller |
</details>

## Privacy

Display Engine runs without an account. Downloads and favorites from "Discover" are counted
anonymously, and only include a random identifier of your installation. The program also goes
online for "Discover", for websites on the display, for weather and map, and for looking for
updates, which you can turn off. With a display that has not been tested yet, the program asks
once whether everything looks right; your answer is only sent if you give one. The details are in the program under
*Settings → About*.

## Help and reporting issues

<p align="center">
  <b>Need help?</b> Ask on Discord.<br><br>
  <a href="https://discord.gg/CmCXZhAr59"><img alt="Join the Discord" src="https://img.shields.io/badge/Join_the_Discord-5865f2?style=for-the-badge&logo=discord&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/VeridonNetzwerk/display-engine/issues/new?template=bug_report.yml"><img alt="Report a bug" src="https://img.shields.io/badge/Report_a_bug-c4485e?style=for-the-badge&logo=github&logoColor=white"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/issues/new?template=display_support.yml"><img alt="Display not detected" src="https://img.shields.io/badge/Display_not_detected-5d6b78?style=for-the-badge&logo=usb&logoColor=white"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/issues/new?template=feature_request.yml"><img alt="Suggest an idea" src="https://img.shields.io/badge/Suggest_an_idea-e8862f?style=for-the-badge&logo=github&logoColor=white"></a>
</p>

<table>
<tr>
<td width="33%" valign="top">
<h3>Your setup</h3>
<p>Display model and Display Engine version (<i>Settings → About</i>).</p>
</td>
<td width="33%" valign="top">
<h3>What happened</h3>
<p>What you did, what you saw and what you expected. A screenshot helps.</p>
</td>
<td width="33%" valign="top">
<h3>Crashes</h3>
<p>Attach the log from <i>Settings → About → Crash log</i>. It stays on your PC until you send it.</p>
</td>
</tr>
</table>

A problematic theme in "Discover"? Use the flag next to it, right in the app.

## Supporting

<h3 align="center">Help keep the project up to date.</h3>

<p align="center">
  Display Engine is free and stays free. Want to support this project?<br>
  A small donation helps, and on Discord you can tell us whether your display works.
</p>

<p align="center">
  <a href="https://www.paypal.com/donate/?hosted_button_id=972P9WTWE7RBU"><img alt="Donate with PayPal" height="44" src="https://img.shields.io/badge/Donate_with_PayPal-ffc439?style=for-the-badge&logo=paypal&logoColor=002f86"></a>
  &nbsp;&nbsp;
  <a href="https://discord.gg/CmCXZhAr59"><img alt="Join the Discord" height="44" src="https://img.shields.io/badge/Join_the_Discord-5865f2?style=for-the-badge&logo=discord&logoColor=white"></a>
</p>

## Acknowledgements

| Thanks to | for | License |
|---|---|---|
| [PawnIO](https://github.com/namazso/PawnIO) by namazso | CPU temperature and power ([shipped unmodified](crates/de-sensors/pawnio)) | GPL-2.0-or-later, modules LGPL-2.1 |
| [Open-Meteo](https://open-meteo.com/) | weather data | CC BY 4.0 |
| [turing-smart-screen-python](https://github.com/mathoudebine/turing-smart-screen-python), libre-panel, Bezel | theme formats the converter reads | |
| [lian-li-linux](https://github.com/sgtaziz/lian-li-linux), [OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub) | how Lian Li and Corsair screens are addressed | |
| You | sharing themes and reporting bugs | |

### Built with

<p>
  <a href="https://www.rust-lang.org"><img alt="Rust" src="https://img.shields.io/badge/Rust-000000?style=flat-square&logo=rust&logoColor=white"></a>
  <a href="https://slint.dev"><img alt="Slint" src="https://img.shields.io/badge/Slint-2379f4?style=flat-square"></a>
  <a href="https://github.com/microsoft/windows-rs"><img alt="windows-rs" src="https://img.shields.io/badge/windows--rs-0078d4?style=flat-square&logo=windows&logoColor=white"></a>
  <a href="https://github.com/wravery/webview2-rs"><img alt="webview2-com" src="https://img.shields.io/badge/webview2--com-0f7c5a?style=flat-square&logo=microsoftedge&logoColor=white"></a>
  <a href="https://github.com/kevinmehall/nusb"><img alt="nusb" src="https://img.shields.io/badge/nusb-5d6b78?style=flat-square&logo=usb&logoColor=white"></a>
  <a href="https://github.com/image-rs/image"><img alt="image" src="https://img.shields.io/badge/image-7a5ea8?style=flat-square"></a>
  <a href="https://github.com/tauri-apps/tray-icon"><img alt="tray-icon" src="https://img.shields.io/badge/tray--icon-24c8db?style=flat-square&logo=tauri&logoColor=white"></a>
  <a href="https://github.com/PolyMeilex/rfd"><img alt="rfd" src="https://img.shields.io/badge/rfd-8a6d3b?style=flat-square"></a>
  <a href="https://github.com/alexheretic/ab-glyph"><img alt="ab_glyph" src="https://img.shields.io/badge/ab__glyph-444444?style=flat-square"></a>
</p>

## Note on AI

Large parts of this project, that is code, texts and graphics, were created with the help of AI
(Claude by Anthropic; the translations with a local model). Every change is checked and tested
before it is published. Bugs can still be in it; please report them.

## License and Copyright

© 2026 VeridonNetzwerk. Display Engine is under [GPL-3.0-or-later](LICENSE). The themes in the
public collection have their own license, which is listed for each theme.
