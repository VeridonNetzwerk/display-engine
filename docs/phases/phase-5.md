# Phase 5 – Konverter für fremde Themes

Stand: 2026-11-29. **An dein Display habe ich nichts gesendet.** Alles lief gegen das virtuelle
Display.

## Was jetzt geht

- **Neuer Reiter „Konverter“:**
  - „Theme-Datei öffnen …“ nimmt `.turtheme` (TURZX), alte 3,5″-`.data` (TURZX) und
    `theme.yaml` (turing-smart-screen-python).
  - Links stehen eine Vorschau mit Beispielwerten, Format und Größe. Rechts steht der
    **Bericht**: für jedes Element „übernommen“, „angenähert“ oder „verloren“, jeweils mit Grund.
    Ein Klick auf eine der drei Zahlen filtert die Liste.
  - **Auf Display zeigen** speichert das Ergebnis als `.detheme` in
    `Dokumente\Display Engine\Themes`, nimmt es in die Bibliothek auf und zeigt es an.
    Auch **Speichern** und **Im Editor** speichern zuerst.
  - **Als Turing-Theme exportieren:** Das Theme im Editor (sonst das in der Bibliothek gewählte)
    wird als Ordner mit `theme.yaml`, `background.png` und `preview.png` geschrieben. Danach
    zeigt ein Fenster den Bericht.
  - Eine Theme-Datei als Startargument (`display-engine.exe theme.yaml`, also auch „Öffnen mit“)
    öffnet direkt den Konverter.
- **Kommandozeile:**
  - `de theme import <datei> --out x.detheme [--preview x.png] [--english]`
  - `de theme export-turing <theme.detheme> --out ordner [--english]`
  - Beide geben den Bericht aus.
- **Ehrlicher Bericht:** Was Display Engine nicht kann, steht als „verloren“ drin, zum Beispiel
  CPU-Temperatur, Wetter, Pfadanimationen oder Bilder außerhalb des Theme-Ordners. Was nur
  ungefähr gleich ist, steht als „angenähert“ drin, zum Beispiel Ersatzschriften, andere
  Einheiten oder Text-Hintergrundkästen.
- **Formate selbst gelesen, ohne fremden Code:**
  - `.turtheme` und `.data` sind .NET-BinaryFormatter-Dateien. Display Engine liest sie mit einem
    eigenen, begrenzten Leser. Er **führt nichts aus**, kennt nur eine feste Liste von Klassen und
    weist alles andere ab. Die Grenzen liegen bei 64 MB Datei, 200 000 Objekten und 48 Ebenen
    Tiefe.
  - `theme.yaml` liest ein YAML-Parser ohne Zusatzfunktionen. Bilder und Schriften werden nur aus
    dem Theme-Ordner (und dem `fonts`-Ordner von Turing) geladen; Pfade mit `..` nach außen sind
    gesperrt.
  - Was wie umgerechnet wird: [docs/formats/import.md](../formats/import.md).
- **Nebenbei verbessert:**
  - Neue Zahlenformate für Sensorwerte: nur MB, nur GB, GHz, KB/s und MB/s. Sie sind auch im
    Editor wählbar.
  - Chinesische, japanische und koreanische Zeichen sowie Symbole erscheinen jetzt auch dann,
    wenn die gewählte Schrift sie nicht hat. Das Programm nimmt dann zeichenweise Microsoft YaHei,
    Yu Gothic, Malgun Gothic oder Segoe UI Symbol/Emoji.
  - Windows-Schriften in `.ttc`-Dateien (zum Beispiel Microsoft YaHei) werden jetzt gefunden.
- **Tests:** 136 automatische Tests (vorher 125), Clippy ohne Warnungen. Dazu kommt ein Test,
  der echte Beispiel-Themes einliest, wenn man ihm einen Ordner gibt (`DE_SAMPLES`).

## Was ich mit echten Dateien geprüft habe

- **73 `theme.yaml`** aus turing-smart-screen-python: alle ließen sich umwandeln. Die
  Vorschauen habe ich stichprobenartig mit den `preview.png` der Themes verglichen; Lage, Ringe,
  Balken und Texte passen.
- **9 alte `.data`** aus TurzxOpenSource: alle ließen sich umwandeln und sehen den
  Hersteller-Vorschauen ähnlich.
- **`.turtheme`: nur mit selbst gebauten Testdateien** nach der Formatbeschreibung. Eine echte
  `.turtheme`-Datei hatte ich nicht (die Ordner, die ich hatte, enthielten nur ausgepackte
  Bilder). **Das ist ungeprüft.** Bitte probiere eine echte Datei aus (Schritt 4).
- **Turing-Export:** Die erzeugte `theme.yaml` ist gültiges YAML, und Display Engine liest sie
  wieder ein (Hin und zurück, mit Test). **Im Turing-Programm selbst habe ich sie nicht
  geöffnet**, weil das eine Python-Installation mit Adminrechten gebraucht hätte.

## Screenshot

Das eigene Theme „Systemmonitor“, als Turing-Theme exportiert und wieder im Konverter geöffnet.
So zeigt der Bericht, was ein Ausflug nach Turing und zurück kostet. Bilder aus fremden Themes
liegen bewusst nicht im Repository.

![](../screenshots/phase-5/converter.png)

## Testschritte für dich (9,2")

Vorher: Hersteller-App beenden, auch im Infobereich.

1. **Bauen:** `cargo build --release`.
2. **Konverter öffnen:** `display-engine.exe` starten → Reiter „Konverter“.
   **Erwartet:** „Noch nichts geöffnet“ rechts, unten links die Export-Karte.
3. **Turing-Theme:** „Theme-Datei öffnen …“ → eine `theme.yaml` aus
   turing-smart-screen-python, zum Beispiel `res\themes\LandscapeEarth\theme.yaml`.
   **Erwartet:**
   - Vorschau wie das `preview.png` des Themes.
   - Bericht mit 7 übernommen, 3 angenähert und 2 verloren (CPU-Temperatur, RGB-Licht).
4. **Echtes `.turtheme`** (falls du eines hast, zum Beispiel aus der TURZX-App exportiert):
   öffnen.
   **Erwartet:** Vorschau ähnlich wie in der TURZX-App. **Bitte sag mir, was anders aussieht
   oder ob eine Fehlermeldung kommt.** Den genauen Text der roten Box brauche ich dann.
5. **Auf dein Display:** „Auf Display zeigen“.
   **Erwartet:** Dein 9,2" zeigt das umgewandelte Theme mit echten Werten. Im Konverter steht
   grün „In der Bibliothek gespeichert als …“. Ein 480×320-Theme steht eingepasst in der Mitte.
6. **Bearbeiten:** „Im Editor“.
   **Erwartet:** Der Editor zeigt das Theme, alle Ebenen sind einzeln wählbar.
7. **Filter:** im Bericht auf die rote Zahl „verloren“ klicken, dann noch einmal.
   **Erwartet:** zuerst nur die verlorenen Elemente, danach wieder alle.
8. **Export:** Bibliothek → Theme „Systemmonitor“ wählen → Konverter → „Ordner wählen und
   exportieren …“ → einen leeren Ordner wählen.
   **Erwartet:** Ein Fenster mit dem Bericht. Im Ordner liegt `Systemmonitor\theme.yaml` mit
   `background.png` und `preview.png`.
9. **Kaputte Datei:** eine beliebige andere Datei in `.turtheme` umbenennen und öffnen.
   **Erwartet:** eine rote Box mit „… ließ sich nicht umwandeln: …“, kein Absturz.
10. **Kommandozeile:** `target\release\de.exe theme import <pfad zur theme.yaml> --out test.detheme`.
    **Erwartet:** derselbe Bericht als Text und „Gespeichert: ….detheme“.

## Was ich selbst geprüft habe und was nicht

- **Geprüft:**
  - Alle 82 echten Beispieldateien per Test und Vorschaubild.
  - Im Programm (Release-Build, virtuelles Display): Öffnen per Startargument, Vorschau, Bericht
    und „Auf Display zeigen“. Gespeichert, in der Bibliothek und auf dem virtuellen 9,2"
    angezeigt.
  - Abgewiesen werden: fremde .NET-Klassen, abgeschnittene Dateien, Nicht-BinaryFormatter-Dateien
    und Bildpfade nach außen (alles mit Tests).
- **Nicht geprüft:**
  - Echte `.turtheme`-Dateien (siehe oben).
  - Export im Turing-Programm.
  - Im Programm nicht von Hand durchgeklickt: die Windows-Dialoge zum Öffnen und für den
    Exportordner, „Speichern“ und „Im Editor“ aus dem Konverter. Die Logik dahinter ist dieselbe
    wie bei „Auf Display zeigen“.
