<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-banner-night.png">
  <img alt="Display Engine" src="docs/assets/readme-banner.png" width="540">
</picture>
</p>

<h3 align="center">Dein PC hat einen kleinen Bildschirm. Zeig darauf, was du willst.</h3>

<p align="center">
  Bilder, Videos und Live-Themes mit Sensorwerten für die kleinen USB-Displays im PC.<br>
  Für Windows, quelloffen und ohne Konto.
</p>

<p align="center">
  <a href="https://github.com/VeridonNetzwerk/display-engine/releases"><img alt="Display Engine herunterladen" src="https://img.shields.io/badge/Herunterladen-für_Windows-e8862f?style=for-the-badge&logo=windows&logoColor=white"></a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="Lizenz" src="https://img.shields.io/github/license/VeridonNetzwerk/display-engine?style=flat-square&color=e8862f&label=Lizenz"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/stargazers"><img alt="Sterne" src="https://img.shields.io/github/stars/VeridonNetzwerk/display-engine?style=flat-square&color=121418&label=Sterne"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/issues"><img alt="Offene Issues" src="https://img.shields.io/github/issues/VeridonNetzwerk/display-engine?style=flat-square&color=5d6b78&label=Issues"></a>
  <a href="https://github.com/VeridonNetzwerk/display-engine/commits/main"><img alt="Letzter Commit" src="https://img.shields.io/github/last-commit/VeridonNetzwerk/display-engine?style=flat-square&color=5d6b78&label=Letzter%20Commit"></a>
</p>

<p align="center">
  <a href="#themes">Themes</a> &nbsp;·&nbsp;
  <a href="#funktionen">Funktionen</a> &nbsp;·&nbsp;
  <a href="#displays">Displays</a> &nbsp;·&nbsp;
  <a href="#schnellstart">Schnellstart</a> &nbsp;·&nbsp;
  <a href="#selbst-bauen">Selbst bauen</a> &nbsp;·&nbsp;
  <a href="#fehler-melden">Fehler melden</a>
</p>

> **Stand:** frühe Version. Geprüft ist bisher nur der TURZX 9,2″ über USB. Mehr dazu unter
> [Displays](#displays).

## Themes

<p align="center"><img alt="Zehn Themes aus der Sammlung: Life and Death, Bonsai, Tacho, Headphone Beat, Frost Blade, Silhouette Drift, Zero Two und mehr" src="docs/assets/screens/themes.webp"></p>

<p align="center"><sub>Eine kleine Auswahl aus der Sammlung, gezeichnet mit echten Werten eines PCs.</sub></p>

## Funktionen

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screens/library-night.webp">
  <img alt="Bibliothek mit Themes, rechts die Vorschau des gewählten Themes" src="docs/assets/screens/library.webp">
</picture>

### Alles mit einem Klick aufs Display

Bilder, GIFs, Videos, Diashows, Webseiten, gespiegelte Fenster und Themes sammelst du in
deiner Bibliothek. Helligkeit, Farbe, Filter und Spiegelung stellst du für jeden Eintrag
einzeln ein.

<table>
<tr>
<td width="50%" valign="top">
<img alt="Entdecken: öffentliche Theme-Sammlung" src="docs/assets/screens/discover.webp">
<h3>Neue Themes entdecken</h3>
Durchsuche die öffentliche Sammlung kostenlos und filtere nach der Größe deines Displays.
Du siehst jedes Theme vor dem Laden, und deine eigenen kannst du teilen.
</td>
<td width="50%" valign="top">
<img alt="Theme-Editor mit Ebenen und Eigenschaften" src="docs/assets/screens/editor.webp">
<h3>Selbst bauen</h3>
Text, Bilder, Balken, Uhren, Sensorwerte, Musik-Player und Equalizer. Dazu Regen, Schnee,
Blätter, Keyframe-Animationen und 3D-Objekte, auf Wunsch live auf dem Display.
</td>
</tr>
<tr>
<td valign="top">
<img alt="Geräteseite mit dem angeschlossenen Display" src="docs/assets/screens/devices.webp">
<h3>Deine Displays im Blick</h3>
Mehrere Displays zeigen jeweils ihren eigenen Inhalt. Ein Testassistent prüft Rand, Farben
und Drehung.
</td>
<td valign="top">
<img alt="Einstellungen" src="docs/assets/screens/settings.webp">
<h3>Läuft leise mit</h3>
Auf Wunsch startet Display Engine mit Windows unsichtbar im Infobereich. Schließt du das
Fenster, gibt es dessen Speicher wieder frei.
</td>
</tr>
</table>

### Außerdem

- **Live-Werte:** CPU mit Temperatur und Leistung, Grafikkarte, Arbeitsspeicher, Laufwerke,
  Netzwerk, Spiel-FPS, Wetter und Uhrzeit.
- **Konverter:** Themes von TURZX, Turing Smart Screen, libre-panel und Bezel übernehmen. Vor
  dem Speichern siehst du, was übernommen wird und was verloren geht.
- **Profile und Routinen:** ein anderer Look nach Uhrzeit oder solange ein Spiel läuft.
- **Kommandozeile** für alles Wichtige.
- **14 Sprachen**, hell und dunkel.

## Displays

| Display | Stand |
|---|---|
| TURZX 9,2″ (USB) | geprüft |
| Weitere TURZX über USB, 1,6″ bis 14,5″ | ungeprüft |
| Turing Smart Screen Rev. A bis D und baugleiche | ungeprüft |
| WeAct 0,96″ und 3,5″ | ungeprüft |
| Thermalright GrandVision (480×480) | ungeprüft |

Ungeprüft heißt: Der Treiber ist geschrieben, lief aber noch an keinem echten Gerät. Displays
anderer Hersteller, zum Beispiel von Corsair, werden derzeit nicht unterstützt. Hast du eines
der ungeprüften ausprobiert? Dann [schreib kurz, ob es klappt](https://github.com/VeridonNetzwerk/display-engine/issues).

Display Engine sendet nur Befehle, deren Wirkung bekannt ist: Bild, Helligkeit, Drehung.
Firmware- oder Speicherbefehle werden nie gesendet. Ungeprüfte Geräte werden erst beschrieben,
wenn du zustimmst.

## Voraussetzungen

- **Windows 11, 64 Bit.** Windows 10 sollte funktionieren, ist aber nicht geprüft.
- **Administratorrechte.** Display Engine startet immer als Administrator, weil Windows
  CPU-Temperatur und -Leistung nur so herausgibt.
- **Treiber PawnIO** für die CPU-Werte. Der Installer richtet ihn mit ein (siehe unten).
- **WebView2** für Webseiten auf dem Display. Unter Windows 11 ist es schon da.
- **Ein unterstütztes USB-Display.** Ohne Display kannst du Themes trotzdem bauen und in der
  Vorschau ansehen.

## Schnellstart

1. Die neueste `DisplayEngine-<Version>-Setup.exe` unter
   [Releases](https://github.com/VeridonNetzwerk/display-engine/releases) laden.
2. Starten und die Windows-Abfrage bestätigen. Die Setup-Datei ist nicht signiert; warnt
   SmartScreen, auf „Weitere Informationen“ und dann „Trotzdem ausführen“ klicken.
3. Zielordner wählen und festlegen, ob es eine Desktop-Verknüpfung, einen Eintrag im
   Startmenü und den Autostart geben soll.
4. „Installieren“ klicken. Danach startet Display Engine und zeigt dir in einer kurzen Tour
   das Wichtigste.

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
| Einstellungen, Profile, Themes | `%AppData%\Display Engine` |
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

## Datenschutz

Display Engine läuft ohne Konto. Downloads und Favoriten aus „Entdecken“ werden anonym
gezählt, dazu gehört nur eine zufällige Kennung deiner Installation. Ins Internet geht das
Programm außerdem für „Entdecken“, für Webseiten auf dem Display, für Wetter und Karte und
für die Suche nach Updates, die du abschalten kannst. Die Einzelheiten stehen im Programm
unter *Einstellungen → Über*.

## Fehler melden

Fehler, Fragen und Ideen bitte als [Issue auf GitHub](https://github.com/VeridonNetzwerk/display-engine/issues). Hilfreich sind:

- dein Displaymodell
- die Version von Display Engine (*Einstellungen → Über*)
- was du getan hast, was passiert ist und was du erwartet hast
- wenn möglich ein Screenshot
- bei Abstürzen das Absturzprotokoll (*Einstellungen → Über → Absturzprotokoll*). Es bleibt
  auf deinem PC, bis du es selbst anhängst.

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
