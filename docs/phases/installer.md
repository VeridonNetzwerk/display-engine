# Installer

Stand: 2026-12-01. **An dein Display wird dabei nichts gesendet.**

## Was es gibt

- **`crates/de-setup`:** ein Programm, das zugleich Installer und Deinstaller ist. Aufbau und
  Aussehen folgen dem Installer von SpeedScan Manager: eigene Titelleiste mit Sprachwahl
  (Deutsch, English), Hell/Dunkel-Schalter, Minimieren und Schließen; links die Navigation
  *Installieren*, *README* und *Support*; feste Fenstergröße.
- **Installieren:** Zielordner, Häkchen für Desktop-Verknüpfung, Startmenü und Autostart.
  Danach eine Übersicht des Eingerichteten und das Häkchen „Display Engine jetzt starten“.
- **Schon installiert:** Der Installer erkennt die vorhandene Version und bietet
  *Aktualisieren*, *Reparieren* oder *Trotzdem installieren* sowie *Deinstallieren* an.
- **Deinstallieren** (`uninstall.exe` im Programmordner oder unter *Einstellungen → Apps*):
  Häkchen „Einstellungen, Playlists und Themes ebenfalls löschen“, Sicherheitsabfrage, danach
  eine Übersicht. Ohne das Häkchen bleibt `%AppData%\Display Engine` erhalten.
- **Läuft Display Engine gerade,** fragt der Installer nach, bittet das Programm über ein
  Windows-Ereignis (`Local\DisplayEngine.Beenden`) sich zu beenden und beendet es nach 10 s
  notfalls hart.
- **README-Seite:** zeigt die `README.md` des Projekts, die dafür neu geschrieben ist.

## Bauen

```
.\tools\build-installer.ps1 [-Out dist] [-Offline]
```

Ergebnis: `dist\DisplayEngine-<Version>-Setup.exe`.

## Geprüft

- 13 Tests in `de-setup`, darunter ein ganzer Durchlauf Installieren → Aktualisieren →
  Deinstallieren in einer Testumgebung (Dateien, Verknüpfungen, Registry unter HKCU,
  Autostart-Markierung, Daten behalten oder löschen).
- Oberfläche in der Testumgebung (`DE_SETUP_SANDBOX`, nur Debug-Build): Installieren, Fertig,
  erneuter Start mit „Bereits installiert“, Deinstallieren mit Abfrage, README, Support,
  Sprach- und Designwechsel. Bilder: [`docs/screenshots/installer`](../screenshots/installer).

## Ungeprüft

- Der Release-Build mit Adminrechten (UAC-Abfrage), echte Einträge unter `HKLM` und
  `C:\Program Files`, der Autostart über die Aufgabenplanung und das Beenden der echten App
  über das Ereignis.
- Die Setup-Datei ist nicht signiert; SmartScreen kann warnen.
