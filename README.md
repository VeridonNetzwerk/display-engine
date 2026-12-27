<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-night.png">
  <img alt="Display Engine: Themes für die kleinen Bildschirme im PC" src="docs/assets/readme-banner.png">
</picture>

<p align="center">
  Bilder, Videos und Live-Themes mit Sensorwerten für die kleinen USB-Bildschirme im PC.<br>
  Quelloffen und ohne Konto. Downloads und Favoriten aus „Entdecken“ werden anonym gezählt.
</p>

<p align="center">
  <a href="LICENSE"><img alt="Lizenz" src="https://img.shields.io/github/license/VeridonNetzwerk/display-engine?style=flat-square&color=c8a35a&label=Lizenz"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/stargazers"><img alt="Sterne" src="https://img.shields.io/github/stars/VeridonNetzwerk/display-engine?style=flat-square&color=121418&label=Sterne"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/issues"><img alt="Offene Issues" src="https://img.shields.io/github/issues/VeridonNetzwerk/display-engine?style=flat-square&color=5d6b78&label=Issues"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/commits/main"><img alt="Letzter Commit" src="https://img.shields.io/github/last-commit/VeridonNetzwerk/display-engine?style=flat-square&color=5d6b78&label=Letzter%20Commit"></a>
  <img alt="Windows" src="https://img.shields.io/badge/System-Windows-121418?style=flat-square">
</p>

<p align="center">
  <a href="#funktionen">Funktionen</a> &nbsp;·&nbsp;
  <a href="#voraussetzungen">Voraussetzungen</a> &nbsp;·&nbsp;
  <a href="#schnellstart">Schnellstart</a> &nbsp;·&nbsp;
  <a href="#selbst-bauen">Selbst bauen</a> &nbsp;·&nbsp;
  <a href="#fehler-melden">Fehler melden</a> &nbsp;·&nbsp;
  <a href="#unterstützen">Unterstützen</a>
</p>

> **Stand:** frühe Entwicklung. Geprüft ist bisher nur der TURZX 9,2″ über USB. Die Treiber
> für Turing Rev. A–D, WeAct und Thermalright sind geschrieben, aber an keinem echten Gerät
> getestet. Entwurf: [docs/design](docs/design/2026-11-28-display-engine-design.md).

## Funktionen

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screens/library-night.webp">
  <img alt="Bibliothek mit Themes, rechts die Vorschau des gewählten Themes" src="docs/assets/screens/library.webp">
</picture>

**Bibliothek.** Bilder, GIFs, Videos, Diashows, Webseiten, gespiegelte Fenster und Themes
mit einem Klick aufs Display bringen. Helligkeit, Farbe, Filter und Spiegeln stellst du für
jeden Eintrag einzeln ein. Zwischen Tag und Nacht wechselst du links unten.

**Themes mit Sensoren.** CPU mit Temperatur und Leistung, Grafikkarte, Arbeitsspeicher,
Laufwerke, Netzwerk, Spiel-FPS, Wetter, Uhrzeit und mehr, live auf dem Display. Themes können
auch Ton abspielen.

<table>
<tr>
<td width="50%" valign="top">
<img alt="Entdecken: öffentliche Theme-Sammlung" src="docs/assets/screens/discover.webp"><br>
<b>Entdecken.</b> Themes aus einer öffentlichen Sammlung suchen, vorher live mit deinen
eigenen Werten ansehen und kostenlos laden. Eigene Themes teilst du direkt aus dem Programm,
auch als Fork eines anderen Themes.
</td>
<td width="50%" valign="top">
<img alt="Theme-Editor mit Ebenen und Eigenschaften" src="docs/assets/screens/editor.webp"><br>
<b>Theme-Editor.</b> Eigene Themes mit Text, Bildern, Balken, Uhren und Sensorwerten bauen,
mit Ebenen, Assets und Eigenschaften wie in einem Grafikprogramm.
</td>
</tr>
<tr>
<td valign="top">
<img alt="Konverter für Themes anderer Programme" src="docs/assets/screens/converter.webp"><br>
<b>Konverter.</b> Themes von TURZX, Turing Smart Screen, libre-panel und Bezel übernehmen.
Vor dem Speichern siehst du, was übernommen, angenähert oder verloren geht.
</td>
<td valign="top">
<img alt="Einstellungen" src="docs/assets/screens/settings.webp"><br>
<b>Läuft leise mit.</b> Auf Wunsch startet Display Engine beim Anmelden unsichtbar im
Infobereich. Schließt du das Fenster, gibt es seinen Speicher ganz frei.
</td>
</tr>
</table>

Außerdem: mehrere Displays mit jeweils eigenem Inhalt, Playlists und Profile, Routinen
(zum Beispiel ein bestimmtes Theme, solange ein Spiel läuft), ein Testassistent für Rand,
Farben und Drehung und eine Kommandozeile für alles Wichtige.

## Voraussetzungen

- **Windows 11, 64 Bit.** Windows 10 sollte funktionieren, ist aber nicht geprüft.
- **Administratorrechte.** Display Engine startet immer als Administrator, weil Windows
  CPU-Temperatur und -Leistung nur so herausgibt.
- **Treiber PawnIO** für die CPU-Werte. Der Installer richtet ihn mit ein (siehe unten).
- **WebView2** für Webseiten auf dem Display. Unter Windows 11 ist es schon da.
- **Ein USB-Display**, zum Beispiel TURZX, Turing Smart Screen, WeAct oder Thermalright.
  Ohne Display kannst du Themes trotzdem bauen und in der Vorschau ansehen.

## Schnellstart

1. Die neueste `DisplayEngine-<Version>-Setup.exe` unter
   [Releases](https://github.com/VeridonNetzwerk/display-engine/releases) laden.
2. Starten und die Windows-Abfrage bestätigen. Die Setup-Datei ist nicht signiert; warnt
   SmartScreen, auf „Weitere Informationen“ und dann „Trotzdem ausführen“ klicken.
3. Zielordner wählen und festlegen, ob es eine Desktop-Verknüpfung, einen Eintrag im
   Startmenü und den Autostart geben soll.
4. „Installieren“ klicken. Danach startet Display Engine und zeigt dir in einer kurzen Tour
   das Wichtigste.

<p align="center"><img width="560" alt="Installer" src="docs/assets/screens/setup.webp"></p>

Der Installer richtet auch den Treiber **PawnIO** ein (offizielles, signiertes Setup von
[pawnio.eu](https://pawnio.eu), GPL-2.0-or-later, Quelltext unter
[github.com/namazso/PawnIO](https://github.com/namazso/PawnIO)). Display Engine liest damit
nur Temperatur und Energiezähler der CPU. Ist PawnIO schon da, bleibt er unverändert. Beim
Deinstallieren bleibt er stehen, weil andere Programme ihn auch nutzen; entfernen lässt er
sich unter *Einstellungen → Apps*.

Eine neuere Version wird über die alte installiert; deine Einstellungen bleiben. Entfernen
lässt sich das Programm unter *Einstellungen → Apps* oder mit `uninstall.exe` im
Programmordner. Dort wählst du, ob auch deine Einstellungen gelöscht werden.

<details>
<summary><b>Wo die Daten liegen</b></summary>

| Was | Ort |
|---|---|
| Programm | `C:\Program Files\Display Engine` (oder dein Zielordner) |
| Einstellungen, Playlists, Profile, Themes | `%AppData%\Display Engine` |
| Zwischenspeicher der Webansicht | `%LocalAppData%\Display Engine\WebView2` |

Mit der Umgebungsvariable `DISPLAY_ENGINE_CONFIG_DIR` lässt sich der Einstellungsordner
verlegen.
</details>

<details>
<summary><b>Kommandozeile</b></summary>

```
de devices                 angeschlossene Displays (liest nur)
de status                  was gerade wo läuft
de library                 Bibliothek mit Nummern
de put 3 --on 1            Eintrag 3 auf Display 1
de light 60                Helligkeit 60 %
de playlist play Abend     Playlist abspielen
de profile apply Spielen   Profil anwenden
de autostart on            mit Windows starten
de sensors --watch         alle Sensoren live
```

`de --help` zeigt alle Befehle.
</details>

## Selbst bauen

Du brauchst [Rust](https://rustup.rs) (die Version legt `rust-toolchain.toml` fest) und die
Visual Studio Build Tools mit „Desktopentwicklung mit C++“.

```powershell
git clone https://github.com/VeridonNetzwerk/display-engine.git
cd display-engine
cargo build --release
```

Danach liegen in `target\release`:

| Datei | Was |
|---|---|
| `display-engine.exe` | das Programm mit Fenster |
| `de.exe` | die Kommandozeile |
| `display-engine-setup.exe` | ohne eingebettetes Paket: der Deinstaller |

Den fertigen Installer baut `tools\build-installer.ps1`. Er sammelt App, Kommandozeile,
Lizenz und das offizielle PawnIO-Setup (nur wenn Größe, SHA-256 und Signatur stimmen) und
legt `dist\DisplayEngine-<Version>-Setup.exe` ab:

```powershell
.\tools\build-installer.ps1
```

Die Tests laufen mit `cargo test`.

## Sicherheit für dein Display

Display Engine sendet nur Befehle, deren Wirkung bekannt ist: Bild, Helligkeit, Drehung.
Firmware- oder Speicherbefehle werden nie gesendet. Geräte, die noch nicht geprüft sind,
werden erst beschrieben, wenn du zustimmst.

## Fehler melden

Fehler, Fragen und Ideen bitte als
[Issue auf GitHub](https://github.com/VeridonNetzwerk/display-engine/issues). Hilfreich sind:

- dein Displaymodell
- die Version von Display Engine (*Einstellungen → Über*)
- was du getan hast, was passiert ist und was du erwartet hast
- wenn möglich ein Screenshot

Problematische Themes auf „Entdecken“ meldest du direkt im Programm über die Fahne neben dem
Theme.

## Unterstützen

Display Engine ist kostenlos und bleibt es. Wenn es dir gefällt und du die Arbeit
unterstützen willst:

<a href="https://www.paypal.com/donate/?hosted_button_id=972P9WTWE7RBU"><img alt="Mit PayPal spenden" src="https://img.shields.io/badge/Spenden-PayPal-0070ba?style=for-the-badge&logo=paypal&logoColor=white"></a>

Ein Stern auf GitHub und ein geteiltes Theme helfen auch.

## Danksagung

- [PawnIO](https://github.com/namazso/PawnIO) von namazso: Treiber für CPU-Temperatur und
  -Leistung. Mitgeliefert werden das Setup (GPL-2.0-or-later) und zwei Module (LGPL-2.1),
  beides unverändert, siehe `crates/de-sensors/pawnio`.
- [Open-Meteo](https://open-meteo.com/): Wetterdaten (CC BY 4.0)
- Die Projekte, deren Theme-Formate der Konverter liest:
  [turing-smart-screen-python](https://github.com/mathoudebine/turing-smart-screen-python),
  libre-panel und Bezel
- Alle, die Themes teilen und Fehler melden

### Gebaut mit

[Rust](https://www.rust-lang.org) ·
[Slint](https://slint.dev) (Oberfläche) ·
[windows-rs](https://github.com/microsoft/windows-rs) (Media Foundation, Windows-API) ·
[webview2-com](https://github.com/wravery/webview2-rs) ·
[nusb](https://github.com/kevinmehall/nusb) (USB) ·
[image](https://github.com/image-rs/image) ·
[tray-icon](https://github.com/tauri-apps/tray-icon) ·
[rfd](https://github.com/PolyMeilex/rfd) ·
[ab_glyph](https://github.com/alexheretic/ab-glyph)

## Hinweis zu KI

Große Teile dieses Projekts, also Code, Texte und Grafiken, sind mit Hilfe von KI entstanden
(Claude von Anthropic; die Übersetzungen mit einem lokalen Modell). Jede Änderung wird
geprüft und getestet, bevor sie veröffentlicht wird. Fehler können trotzdem drin sein; bitte
melde sie.

## Lizenz und Copyright

© 2026 VeridonNetzwerk. Display Engine steht unter der [GPL-3.0-or-later](LICENSE). Die
Themes in der öffentlichen Sammlung haben ihre eigene Lizenz, die bei jedem Theme steht.
