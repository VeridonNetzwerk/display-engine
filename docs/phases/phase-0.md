# Phase 0 – Fundament

Stand: 2026-11-28 · **Kein Befehl geht an echte Geräte.** Alles läuft gegen das virtuelle Display.

## Was jetzt geht

- **Geräte-Katalog als Daten:** `catalog/turzx/*.toml`, 35 TURZX-USB-Modelle.
  - Status: 9,2" (0092), 8,8" und 12,3" sind „extern bestätigt“, alle anderen „ungeprüft“.
  - Jedes Modell nennt seine Quellen.
  - Ein neues Modell braucht nur eine neue Datei.
- **Compositor** mit Einpassen (füllen, ganz zeigen, strecken), Zoom, Versatz, Drehung
  (0/90/180/270) und Rahmen-Maske (verdeckter Bereich bleibt schwarz).
- **Virtuelles Display:** Fenster in Design-Ausrichtung, Helligkeit simuliert, verdeckter
  Bereich schraffiert.
- **Kommandozeile:** `models`, `show`, `bench`; deutsche Fehlermeldungen; Exit-Code 2 bei
  Bedienfehlern, 1 bei Laufzeitfehlern.
- **Messung:** `bench`, Ergebnis in [measurements.md](../measurements.md). 8,6 MB RAM und
  0,18 % CPU, Ziel erfüllt.
- **Tests:** 25 automatische Tests (`cargo test`), Clippy ohne Warnungen.

## Screenshots

| | |
|---|---|
| 9,2" quer (`--rotate 90`), füllen; oben der verdeckte 18-px-Streifen | ![](../screenshots/phase-0/quer-fuellen.png) |
| 9,2" hochkant, ganz zeigen, Helligkeit 60 %; rechts der verdeckte Streifen | ![](../screenshots/phase-0/hoch-einpassen-60.png) |
| 12,3" quer (`--rotate 270`), Zoom 150 %, Versatz −200/40 | ![](../screenshots/phase-0/quer-zoom-versatz.png) |

## Testschritte für dich

Diese Phase spricht dein 9,2" noch **nicht** an. Die Schritte prüfen nur das Programm.

1. Im Projektordner bauen:
   `cargo build --release`
2. Modelle anzeigen:
   `target\release\display-engine.exe models`
   **Erwartet:** eine Liste mit 35 Zeilen, darunter `turzx-9.2-usb … 480×1920  extern bestätigt`.
3. Ein beliebiges Foto quer anzeigen:
   `target\release\display-engine.exe show C:\Pfad\zu\foto.jpg --virtual turzx-9.2-usb --rotate 90`
   **Erwartet:** Ein breites Fenster zeigt das Foto, oben ein schmaler schraffierter Streifen.
   Esc schließt das Fenster.
4. Dasselbe mit `--fit contain --brightness 40`.
   **Erwartet:** Das ganze Foto ist zu sehen, mit schwarzem Rand, und es ist sichtbar dunkler.
5. Einen Fehler ausprobieren:
   `target\release\display-engine.exe show gibtsnicht.png --virtual turzx-9.2`
   **Erwartet:** zuerst „Bilddatei … nicht gefunden.“ Mit vorhandenem Bild dann „Unbekanntes
   Modell … Meinten Sie: turzx-9.2-usb …?“.
6. Messen:
   `target\release\display-engine.exe bench C:\Pfad\zu\foto.jpg --virtual turzx-9.2-usb --seconds 30 --warmup 5`
   **Erwartet:** RAM unter 35 MB, CPU unter 0,2 % des PCs.

## Offen und ungeprüft

- Der verdeckte Streifen (18 px) und die JPEG-Breite (464) beim 9,2" stammen aus
  libre-panel. Gemessen wird in Phase 1 an deinem Gerät.
- Der Compositor rendert ein unverändertes Bild noch jedes Mal neu. Rendern nur bei
  Änderungen kommt mit der Engine in Phase 1/2.
- Fehlermeldungen des Argument-Parsers (clap) sind noch englisch. Die Übersetzung kommt in
  Phase 2.
