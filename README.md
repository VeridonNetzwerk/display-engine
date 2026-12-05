# Display Engine

Ein Programm für die kleinen USB-Bildschirme im PC (TURZX, Turing Smart Screen,
Thermalright und ähnliche). Quelloffen, offline, ohne Telemetrie und ohne Konto.

**Stand:** frühe Entwicklung. Geprüft ist bisher nur der TURZX 9,2" über USB. Die Treiber für
Turing Rev. A–D, WeAct und Thermalright sind geschrieben, aber an keinem echten Gerät getestet.
Entwurf: [docs/design](docs/design/2026-11-28-display-engine-design.md).

## Was es kann

- **Bibliothek:** Bilder, GIFs, Videos, Diashows, Webseiten, gespiegelte Fenster und Themes
  per Klick auf ein Display bringen.
- **Themes mit Sensoren:** CPU (auch Temperatur und Leistung), Grafikkarte, Arbeitsspeicher,
  Laufwerke, Netzwerk, Spiel-FPS, Wetter, Uhrzeit und mehr, live auf dem Display. Themes
  können auch Ton abspielen.
- **Theme-Editor:** eigene Themes mit Text, Bildern, Balken und Sensorwerten bauen.
- **Konverter:** Themes von TURZX, Turing Smart Screen, libre-panel und Bezel übernehmen.
- **Entdecken:** Themes aus einer öffentlichen Sammlung suchen, ansehen und kostenlos
  herunterladen. Eigene Themes lassen sich direkt aus dem Programm teilen.
- **Mehrere Displays, Playlists und Profile:** jedem Display etwas anderes zeigen,
  Einträge im Wechsel abspielen, ganze Zusammenstellungen speichern.
- **Testassistent:** prüft Rand, Farben und Drehung eines Displays; Farben lassen sich nach
  Auge kalibrieren.
- **Infobereich und Autostart:** läuft auf Wunsch beim Anmelden unsichtbar im Infobereich.
- **Kommandozeile `de`:** alles Wichtige auch ohne Fenster steuern.

## Installieren

1. `DisplayEngine-<Version>-Setup.exe` starten und die Windows-Abfrage bestätigen.
2. Zielordner wählen und festlegen, ob es eine Desktop-Verknüpfung, einen Eintrag im
   Startmenü und den Autostart geben soll.
3. „Installieren“ klicken. Danach kann Display Engine gleich starten.

Der Installer richtet auch den Treiber **PawnIO** ein (offizielles, signiertes Setup von
[pawnio.eu](https://pawnio.eu), GPL-2.0-or-later, Quelltext unter
[github.com/namazso/PawnIO](https://github.com/namazso/PawnIO)). Windows gibt die
CPU-Temperatur nur über einen solchen Treiber heraus. Display Engine liest damit nur
Temperatur und Energiezähler der CPU. Ist PawnIO schon da, bleibt er unverändert. Beim
Deinstallieren bleibt er stehen, weil andere Programme ihn auch nutzen; entfernen lässt er
sich unter *Einstellungen → Apps*.

Eine neuere Version wird über die alte installiert; die Einstellungen bleiben erhalten.
Entfernen lässt sich das Programm unter *Einstellungen → Apps* oder mit `uninstall.exe` im
Programmordner. Dort kannst du wählen, ob auch deine Einstellungen gelöscht werden.

Die Setup-Datei ist nicht signiert. Windows SmartScreen kann deshalb beim ersten Start warnen
(„Weitere Informationen“ → „Trotzdem ausführen“).

## Wo die Daten liegen

| Was | Ort |
|---|---|
| Programm | `C:\Program Files\Display Engine` (oder dein Zielordner) |
| Einstellungen, Playlists, Profile, Themes | `%AppData%\Display Engine` |
| Zwischenspeicher der Webansicht | `%LocalAppData%\Display Engine\WebView2` |

Mit der Umgebungsvariable `DISPLAY_ENGINE_CONFIG_DIR` lässt sich der Einstellungsordner
verlegen.

## Kommandozeile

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

## Sicherheit für dein Display

Display Engine sendet nur Befehle, deren Wirkung bekannt ist: Bild, Helligkeit, Drehung.
Firmware- oder Speicherbefehle werden nie gesendet. Geräte, die noch nicht geprüft sind,
werden erst beschrieben, wenn du zustimmst.

## Hilfe und Fehler melden

Fragen, Fehler und Ideen bitte als Issue auf
[GitHub](https://github.com/VeridonNetzwerk/display-engine/issues), am besten mit Displaymodell
und einer kurzen Beschreibung.

## Lizenz

GPL-3.0-or-later. Siehe [LICENSE](LICENSE).

Mitgeliefert: das Setup des Treibers PawnIO (GPL-2.0-or-later, unverändert) und zwei
PawnIO-Module (LGPL-2.1, unverändert, siehe `crates/de-sensors/pawnio`). Wetterdaten von
[Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0).
