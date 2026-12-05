# Phase 4 – Sensoren und Themes

Stand: 2026-11-29. **An dein Display habe ich nichts gesendet.** Alles lief gegen das virtuelle
Display und mit den Sensoren dieses PCs.

Alle drei Teile sind fertig: Sensoren, das eigene Theme-Format mit Live-Werten und der
Theme-Editor.

## Was jetzt geht

- **Sensoren, selbst ausgelesen** (ohne Dienst, ohne Zusatzprogramm):
  - CPU-Last gesamt und je Kern, CPU-Takt, RAM, Laufzeit, Netz ↓/↑, Laufwerke.
  - GPU-Last, VRAM, GPU-Temperatur, GPU-Takt und Lüfterdrehzahl für alle Hersteller, so wie
    der Task-Manager sie liest.
  - Bei NVIDIA zusätzlich Lüfter in % und Leistung in Watt aus dem Treiber.
  - Gelesen wird nur, was ein laufendes Theme braucht.
  - Alle Namen und Quellen: [docs/formats/detheme.md](../formats/detheme.md#sensoren).
- **CPU-Temperatur fehlt noch.** Dafür braucht es den Treiber PawnIO, und dessen Lizenz,
  Installation und Signatur sind noch nicht geprüft. Ich baue das erst, wenn das geklärt ist.
- **Eigenes Theme-Format `.detheme`:**
  - Ein ZIP mit `theme.json` und `assets/`, beschrieben in [detheme.md](../formats/detheme.md),
    dazu ein JSON-Schema für andere Programme.
  - Ebenen: Fläche, Bild, Text, Sensorwert, Balken, Ring, Verlauf und Uhr.
  - Positionen relativ zur Leinwand, Schriften aus Windows oder aus dem Theme.
  - Reine Daten: keine Skripte, keine Pfade nach außen, Größengrenzen. Fremde oder gefährliche
    Einträge im ZIP (`../`) werden ignoriert und nie entpackt (mit Test).
- **Beispiel-Theme „Systemmonitor“** für das 9,2" (1920×462), eigene Gestaltung:
  CPU- und GPU-Ring, große Uhr mit Datum, RAM- und VRAM-Balken, Netz-Verlauf.
  Liegt in `themes/systemmonitor/`.
- **In der App:** „Dateien hinzufügen“ nimmt jetzt auch `.detheme`. Themes haben das Abzeichen
  THEME und laufen wie Videos weiter, bis du etwas anderes zeigst. Sie werden jede Sekunde neu
  gezeichnet. Einpassen, Drehung und Vordergrund gelten wie bei Bildern.
- **Kommandozeile:**
  - `de sensors` listet alle Sensoren dieses PCs mit Wert, `--watch` jede Sekunde neu.
  - `de theme check|pack|render` prüft ein Theme, packt einen Ordner zu `.detheme` und zeichnet
    es als PNG.
- **Theme-Editor** (Reiter „Editor“, Teil 3):
  - Start mit der Vorlage „Systemmonitor“, leer in der Größe des gewählten Displays oder mit
    einem vorhandenen `.detheme`. Aus der Bibliothek: Theme wählen → „Im Editor bearbeiten“.
  - Leinwand mit Live-Werten (jede Sekunde neu). Ebene anklicken wählt sie, Ziehen verschiebt,
    die Ecke unten rechts ändert die Größe. Ränder und Mitte rasten ein (abschaltbar).
  - Tasten: Pfeile 1 Pixel (mit Umschalt 10), Entf löscht, Strg+D kopiert, Strg+Z/Strg+Y,
    Strg+S speichert.
  - Ebenenliste (oberste zuerst) mit Hoch/Runter, Kopie, Löschen. Acht Ebenenarten zum
    Hinzufügen, Bilder werden ins Theme übernommen.
  - Eigenschaften je Ebene: Lage und Größe in Pixeln, Farben (mit Vorschlägen), Text, Schrift
    (alle Windows-Schriften oder eine eigene Datei), Sensor (Liste mit den aktuellen Werten dieses
    PCs), Bereich, Uhrmuster, Ausrichtung. Falsche Eingaben werden nicht übernommen, eine rote
    Zeile sagt warum.
  - **Auf Display zeigen** speichert (ohne Dialog in `Dokumente\Display Engine\Themes`, falls
    noch keine Datei da ist), nimmt das Theme in die Bibliothek auf und zeigt es an. Läuft das
    Theme schon auf dem Display, lädt Speichern es dort neu.
  - Bei ungespeicherten Änderungen fragt Display Engine vor Neu, Öffnen und Beenden.
- **Tests:** 125 automatische Tests (vorher 112), Clippy ohne Warnungen.

## Messung

Release-Build, virtuelles Display, „Systemmonitor“ läuft (1 Bild/s), je 20 s:

| Zustand | RAM | CPU | Ziel aus dem Entwurf |
|---|---|---|---|
| Fenster offen | 45 MB | 0,04 % | – |
| Nur Infobereich | 36 MB | 0,04 % | ≤ 40 MB, ≤ 0,5 % |

Mit offenem Editor braucht das Programm 56–74 MB. Nach dem Schließen des Fensters gibt der
Editor seinen Speicher frei: 36,6 MB und 0,07 % CPU im Infobereich, das Theme läuft weiter.

Ein Bild zeichnen dauert 2,2 ms. Alle Sensoren dieses PCs jede Sekunde auslesen
(`de sensors --watch`) kostet 0,03 % CPU.

**Was ich unterwegs geändert habe, weil die Zahlen nicht passten:**
- Mit der ersten Schriftbibliothek (fontdue) lag das Theme bei 142 MB, denn sie bereitet beim
  Laden alle 5395 Zeichen von Segoe UI vor (21 MB je Schriftschnitt). Jetzt nutze ich `ab_glyph`,
  das Zeichen erst beim Zeichnen liest.
- NVIDIAs Bibliothek NVML kostet 21 MB. Temperatur und Takt kommen jetzt direkt von Windows
  (1,9 MB). NVML lädt nur noch, wenn ein Theme Lüfter in % oder Watt anzeigt.

## Screenshots

| | |
|---|---|
| „Systemmonitor“ mit den echten Werten dieses PCs (`de theme render`) | ![](../screenshots/phase-4/systemmonitor.png) |
| In der App: Theme auf dem virtuellen 9,2" | ![](../screenshots/phase-4/app-theme.png) |
| Editor: GPU-Wert gewählt, Eigenschaften rechts | ![](../screenshots/phase-4/editor.png) |
| Editor: Sensor wählen, mit den Werten dieses PCs | ![](../screenshots/phase-4/editor-sensor.png) |

## Testschritte für dich (9,2")

Vorher: Hersteller-App beenden, auch im Infobereich.

1. **Bauen:** `cargo build --release`.
2. **Sensoren:** in einer Konsole `target\release\de.exe sensors`.
   **Erwartet:** eine Liste mit CPU, Kernen, RAM, Netz, Laufwerken und GPU-Werten.
   **Bitte vergleiche drei Werte mit dem Task-Manager:** CPU-Last, GPU-Temperatur und
   GPU-Auslastung. Kleine Abweichungen sind normal, weil die Zeitpunkte nicht gleich sind.
   Mit Adminrechten (Display Engine startet immer so) sollte es gleich aussehen. Bitte sag mir,
   falls ein Wert fehlt.
3. **Theme packen:** `target\release\de.exe theme pack themes\systemmonitor Systemmonitor.detheme`.
   **Erwartet:** „Gespeichert: Systemmonitor.detheme“.
4. **Theme in der App:** `display-engine.exe` starten → „Dateien hinzufügen“ → Dateityp
   „Themes (.detheme)“ → `Systemmonitor.detheme` → Kachel anklicken → „Anzeigen“.
   **Erwartet:**
   - Auf dem Display stehen CPU- und GPU-Ring, Uhr, Datum, RAM, VRAM und Netz.
   - Die Werte ändern sich jede Sekunde, die Uhr springt zur vollen Minute.
5. **Last erzeugen:** ein Spiel oder ein Video starten.
   **Erwartet:** GPU-Ring und Temperatur steigen.
6. **Fenster schließen** (X).
   **Erwartet:** Das Theme läuft weiter.
7. **Neustart:** Infobereich → Beenden, neu starten.
   **Erwartet:** Das Theme läuft kurz nach dem Start wieder.
8. **Kaputtes Theme:** in `themes\systemmonitor\theme.json` bei einer Ebene `"cpu.load"` in
   `"cpu.lsat"` ändern, dann `de.exe theme check themes\systemmonitor`.
   **Erwartet:** „Ebene …: unbekannter Sensor „cpu.lsat““. Danach die Änderung zurücknehmen.
9. **Editor:** Reiter „Editor“ → „Mit Vorlage starten“.
   **Erwartet:** Das Systemmonitor-Theme mit den Werten dieses PCs, die Uhr läuft.
10. **Verschieben:** den CPU-Ring anklicken und ziehen, dann an der Ecke unten rechts größer
    ziehen. Mit Strg+Z zurück.
    **Erwartet:** Rahmen und Bild folgen der Maus, Strg+Z stellt den alten Stand her.
11. **Eigene Ebene:** „+ Sensorwert“ → rechts bei „Sensor“ die Liste öffnen → „GPU-Temperatur“.
    Größe auf 80 px, Farbe auf ein Orange aus den Vorschlägen.
    **Erwartet:** Die Temperatur erscheint in der Mitte, groß und orange.
12. **Auf dein Display:** „Auf Display zeigen“.
    **Erwartet:** Dein 9,2" zeigt genau das Theme aus dem Editor. Die Datei liegt in
    `Dokumente\Display Engine\Themes`. Bitte sag mir, ob Lage und Schriftgröße auf dem echten
    Display so aussehen wie im Editor.
13. **Ungespeichert beenden:** etwas verschieben, dann Infobereich → Beenden.
    **Erwartet:** Frage „Änderungen speichern?“. „Abbrechen“ lässt das Programm laufen, „Nein“
    beendet ohne Speichern, „Ja“ speichert vorher.

## Was ich selbst geprüft habe und was nicht

- **Geprüft:**
  - Alle Sensoren auf diesem PC (Ryzen 7 5700X3D, RTX 5060 Ti). Die GPU-Temperatur von Windows
    stimmte mit der von NVIDIA überein (32,1 °C gegen 32 °C).
  - Das Theme in der App per Screenshot und mit Messung.
  - Editor: Vorlage laden, Ebene wählen und ziehen, Uhr hinzufügen, Sensor über die Liste
    wechseln, „Auf Display zeigen“ (gespeichert, in der Bibliothek, auf dem virtuellen Display),
    „Im Editor bearbeiten“ aus der Bibliothek, Speicher nach dem Schließen.
  - Laden, Prüfen und Speichern von Themes mit Tests, auch absichtlich kaputte ZIP-Dateien.
- **Nicht geprüft:**
  - Ich habe ohne Adminrechte getestet. Ob Windows mit Adminrechten andere Werte liefert,
    zeigt Schritt 2.
  - Lüfterdrehzahl: Windows meldete hier keine (die Lüfter standen still). Ob sie unter Last
    kommt, ist offen.
  - AMD- und Intel-GPUs konnte ich nicht testen.
  - Wie das Theme auf dem echten 9,2" aussieht, sind deine Schritte oben.
  - Im Editor nicht von Hand durchgeklickt: Bild- und Schriftdatei wählen (die Logik dahinter
    ist getestet, der Windows-Dialog nicht), Speichern unter, Rückfrage beim Beenden.
