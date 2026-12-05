# Phase 3 – Bewegte Inhalte

Stand: 2026-11-29. Display Engine spielt jetzt GIFs, Videos und Diashows ab und legt auf Wunsch
ein durchsichtiges Bild darüber. **An dein Display habe ich nichts gesendet.** Alles unten lief
gegen das virtuelle Display.

Teil 2 (weiter unten) bringt Webseiten, eigene HTML-Dateien und das Spiegeln von Programmfenstern.

## Was jetzt geht

- **Animierte GIFs.** Sie laufen in Schleife und halten die Bildzeiten aus der Datei ein.
  Eine Bildzeit von 0 ms wird, wie in Browsern, als 100 ms gespielt.
- **Videos** (MP4, M4V, MOV, WMV, AVI, MKV):
  - Abgespielt wird mit dem in Windows eingebauten Decoder, ohne Zusatzsoftware.
  - Videos laufen in Schleife, Ton wird nicht gelesen.
  - Ob eine Datei läuft, hängt vom Codec darin ab. H.264 geht immer.
- **Diashow aus Ordner:**
  - Die Bilder eines Ordners laufen nacheinander, mit 2–120 s je Bild.
  - Kaputte Bilder werden übersprungen.
- **Vordergrund:**
  - Jeder Eintrag kann ein durchsichtiges PNG bekommen, zum Beispiel einen Rahmen, ein Logo oder einen Balken.
  - Es liegt über Bild, GIF, Video oder Diashow.
  - Display Engine mischt beides selbst und schickt ein fertiges Bild. Dafür gibt es keinen neuen Gerätebefehl.
- **So kommen Bilder auf dein 9,2":**
  - Jedes Animationsbild geht als JPEG mit Befehl 101, genau wie große Standbilder in Phase 1.
  - Ein ungeprüfter Video-Befehl wird nicht benutzt.
  - Vor dem ersten JPEG wird die obere Ebene einmal mit einem durchsichtigen PNG (102) geleert.
  - Ein Standbild danach geht wieder als PNG.
- **Takt:**
  - Kommt das Senden nicht hinterher, überspringt Display Engine Bilder, statt sie aufzustauen.
  - Dekodieren und Einpassen laufen in einem eigenen Thread, gleichzeitig mit dem Senden.
- **Abziehen und Wiederanstecken:** Die Animation pausiert und läuft nach dem Wiederanstecken weiter.
- **Kaputte Datei:** Die Animation stoppt mit dem Hinweis „Animation auf … angehalten“.
- **Bibliothek:**
  - „Dateien hinzufügen“ nimmt Bilder, GIFs und Videos.
  - „Ordner hinzufügen“ nimmt alles Passende aus einem Ordner.
  - „Diashow aus Ordner“ legt einen Ordner als Diashow an.
  - Die Kacheln zeigen ein Abzeichen GIF / VIDEO / DIASHOW.
  - Neuer Filter „Art“: Alle, Bilder oder Bewegt.
- **Rechte Spalte:**
  - Neue Karte „Ebenen“ mit dem Vordergrund und bei Diashows der Zeit je Bild.
  - Die Spalte scrollt, „Anzeigen“ bleibt immer sichtbar.
  - Die Vorschau zeigt bei bewegten Inhalten das erste Bild.
- **Beim Start** läuft ein GIF, Video oder eine Diashow, die zuletzt auf dem Display war, wieder an.
- **Kommandozeile:**
  - `de play datei.mp4` und `de play datei.gif` spielen direkt auf dem echten Display ab.
  - Alle 10 s steht die erreichte Bildrate da.
  - `de bench` nimmt jetzt auch GIFs und Videos.
- **Tests:** 85 automatische Tests (vorher 63), Clippy ohne Warnungen.
  - Ein Test schreibt ein eigenes kleines Video mit dem Windows-Encoder.
  - Er liest es wieder und prüft Farben, Bildzeit und Schleife.

## Messung

Release-Build, virtuelles Display (ohne JPEG und ohne USB), Fenster offen bzw. nur Infobereich,
je 20 s. Die Testvideos habe ich selbst erzeugt; sie zeigen nur Farbflächen.

| Inhalt | Fenster offen | Nur Infobereich |
|---|---|---|
| GIF 960×240, 16 Bilder/s | 36 MB, 0,9 % | 27 MB, 0,9 % |
| Diashow | 35 MB, 0,01 % | 25 MB, 0,01 % |
| Video 1280×720, 30 Bilder/s | 126 MB, 3,2 % | 117 MB, 3,6 % |
| Video 1920×1080, 30 Bilder/s | 228 MB, 4,4 % | 218 MB, 5,1 % |

Schaffbare Bildrate ohne USB (Dekodieren + Einpassen + JPEG, 9,2" quer):
GIF 75, 720p 73, 1080p 60 Bilder/s. Wie viele Bilder pro Sekunde dein Display über USB
annimmt, ist **ungeprüft**. Das zeigt Schritt 4 unten.

**Ehrlich zum Speicher:**
- Videos brauchen viel RAM, und das wächst mit der Auflösung des Videos (240p: 22 MB, 480p: 51 MB,
  720p: 93 MB, 1080p: 191 MB im reinen Abspieltest).
- Fast alles davon belegt der Windows-H.264-Decoder selbst.
- Ich habe ein anderes Ausgabeformat und weniger Decoder-Threads probiert. Beides ändert nichts,
  denn Windows nimmt die Thread-Zahl nachträglich nicht mehr an.
- Bei 1080p liegt Display Engine damit über dem Ziel von 150 MB.
- **Für die kleinen Displays reicht 720p völlig.** Das 9,2" zeigt ohnehin nur 1920×462.
- Das Abspielen verkleinerter Videos per Windows (oder ein eigener Decoder) kommt auf die Liste.

## Screenshots

| | |
|---|---|
| Video ausgewählt, mit Vordergrund „Rahmen.png“ (Balken und Rahmen über dem Video) | ![](../screenshots/phase-3/video.png) |
| Diashow ausgewählt: Zeit je Bild, Vordergrund, Abzeichen DIASHOW | ![](../screenshots/phase-3/diashow.png) |
| Englisch, GIF auf dem Display | ![](../screenshots/phase-3/englisch.png) |

Alle Bilder, das GIF, der Rahmen und die Testvideos sind selbst erzeugt.

## Testschritte für dich (9,2")

Vorher: Hersteller-App beenden, auch im Infobereich.

1. **Bauen:** `cargo build --release`, dann `target\release\display-engine.exe` starten.
   **Erwartet:** Links unter „Hinzufügen“ gibt es drei Knöpfe, darunter „Diashow aus Ordner“.
2. **GIF:** „Dateien hinzufügen“ → ein animiertes GIF wählen → Kachel anklicken → „Anzeigen“.
   **Erwartet:**
   - Das GIF läuft auf dem Display in Schleife.
   - Die Kachel hat das Abzeichen GIF.
   - Unten steht „Gezeigt auf TURZX 9,2" USB“.
3. **Video:** „Dateien hinzufügen“ → ein MP4 wählen (am besten 720p oder 1080p) → „Anzeigen“.
   **Erwartet:** Das Video läuft auf dem Display in Schleife.
   Bitte sag mir, ob es flüssig wirkt oder ruckelt.
4. **Bildrate messen:** Fenster ganz beenden (Infobereich → Beenden). Dann in einer Konsole:
   `target\release\de.exe play <dein-video.mp4>`
   **Erwartet:** Das Video läuft, und alle 10 s steht „… Bilder/s“ da.
   **Bitte schick mir die Zahl.** Sie zeigt, wie schnell dein Display JPEGs annimmt.
   Beenden mit Strg+C.
5. **Diashow:** „Diashow aus Ordner“ → einen Ordner mit Fotos wählen → rechts „Je Bild“ auf
   etwa 5 s stellen → „Anzeigen“.
   **Erwartet:** Alle 5 s kommt das nächste Foto.
   Ändern der Zeit gilt ab dem nächsten „Anzeigen“.
6. **Vordergrund:** ein Bild oder Video wählen → bei „Vordergrund“ auf „Wählen …“ → ein PNG mit
   durchsichtigen Stellen wählen → „Anzeigen“.
   **Erwartet:**
   - Die Vorschau zeigt das PNG über dem Inhalt.
   - Auf dem Display liegt es auch darüber, bei Videos auf jedem Bild.
   - Das ✕ daneben entfernt den Vordergrund wieder.
7. **Abziehen während des Videos:** USB-Kabel ziehen, ein paar Sekunden warten, wieder einstecken.
   **Erwartet:** Nach 2–4 s läuft das Video weiter.
8. **Zurück zum Standbild:** ein normales Foto anklicken → „Anzeigen“.
   **Erwartet:** Das Video stoppt und das Foto steht.
   Achte bitte darauf, ob dabei Reste des Videos sichtbar bleiben.
9. **Fenster schließen** (X), während ein Video läuft.
   **Erwartet:** Das Video läuft auf dem Display weiter.
10. **Neustart:** Infobereich → Beenden, dann neu starten.
    **Erwartet:** Das zuletzt gezeigte Video oder GIF läuft kurz nach dem Start wieder.
11. **Filter:** links bei „Art“ auf „Bewegt“.
    **Erwartet:** Nur GIFs, Videos und Diashows bleiben sichtbar.

Falls etwas anders ist, reicht ein Foto oder Screenshot und die Nummer des Schritts.

## Was ich selbst geprüft habe und was nicht

- **Geprüft:**
  - GIF, Video und Diashow laufen am virtuellen Display.
  - Der Vordergrund wird gemischt.
  - Das Fenster habe ich in allen drei Fällen per Screenshot geprüft, auf Deutsch und Englisch.
  - Engine-Logik mit Tests: Takt, Überspringen, Pause ohne Verbindung, Wiederanstecken, kaputte Datei, kein Öffnen ungeprüfter Geräte.
  - Der TURZX-Treiber schickt Animationsbilder als 101 und leert vorher einmal die obere Ebene (Test mit nachgebautem Gerät).
- **Nicht geprüft:**
  - Durchgeklickt habe ich das Fenster nicht. Die Auswahl kam aus der gespeicherten Einstellung.
  - Bildrate, Flüssigkeit und Verhalten am echten 9,2" sind deine Schritte oben.
  - Videos mit anderen Codecs (HEVC, VP9 …) habe ich nicht getestet. Ob sie gehen, hängt von den Erweiterungen in deinem Windows ab.

---

# Teil 2 – Webseiten und Programmfenster

Stand: 2026-11-29. **An dein Display habe ich auch hier nichts gesendet.**

## Was jetzt geht

- **Webseite hinzufügen:**
  - Links unter „Hinzufügen“ öffnet ein Dialog. Dort gibst du eine Adresse ein (`wetter.example`
    reicht, `https://` ergänzt Display Engine selbst) oder wählst mit „HTML-Datei wählen …“
    eine Datei auf deinem PC.
  - Die Seite wird unsichtbar in genau der Größe geladen, die dein Display zeigt. Uhren,
    Dashboards und eigene HTML-Szenen laufen also mit ihrer echten Bewegung.
  - Gezeichnet wird mit Microsoft Edge WebView2, das bei Windows 11 schon dabei ist.
  - **Ohne Adminrechte:** Webseiten führen fremdes JavaScript aus. Läuft Display Engine mit
    Adminrechten (der Normalfall), startet es den Browser deshalb in einem eigenen
    Hilfsprozess mit deinen normalen Rechten. Gestartet wird er über den Windows-Explorer.
    Die Bilder kommen über eine Named Pipe zurück, die nur du, SYSTEM und Administratoren
    öffnen dürfen. Der Helfer endet, sobald keine Webseite mehr läuft, auch wenn Display Engine
    abstürzt (beides geprüft).
  - Gespeichert wird nur die Adresse. Cookies und Cache liegen in einem eigenen Ordner von
    Display Engine (`%LOCALAPPDATA%\Display Engine\WebView2`), getrennt von deinem Browser.
- **Fenster spiegeln:**
  - Der Dialog listet die offenen Programmfenster mit Titel und Programmname. Ein Klick legt
    das Fenster als Eintrag an.
  - Der Inhalt wird laufend übertragen, auch wenn das Fenster verdeckt ist.
  - Ist es minimiert, bleibt das letzte Bild stehen.
  - Wird das Programm neu gestartet, findet Display Engine das Fenster wieder: erst nach
    Programm und Titel, dann nur nach Programm.
  - Ist es geschlossen, hält die Wiedergabe mit dem Hinweis „Fenster … ist nicht offen“.
- **Bilder pro Sekunde:** Für Webseiten und Fenster gibt es in der Karte „Ebenen“ einen Regler
  von 1–30 Bildern/s. Voreingestellt sind 5, das spart CPU und reicht für Uhren und Anzeigen.
- **Vordergrund** und **Einpassen** (Füllen, Zoom, Versatz) gelten auch für Webseiten und Fenster.
- **Kacheln:**
  - Abzeichen WEB und FENSTER, beide zählen im Filter als „Bewegt“.
  - Fensterkacheln zeigen ein aktuelles Bild des Fensters.
  - Webseiten zeigen einen ruhigen Verlauf, weil ein Browser pro Kachel zu viel Speicher kosten würde.
  - Lokale HTML-Dateien heißen wie die Datei, Webseiten wie die Adresse ohne `https://www.`.
- **Speicher wird wieder frei:** Zeigst du etwas anderes an, beendet Display Engine den Browser
  komplett (geprüft: danach 0 WebView2-Prozesse).
- **Tests:** 93 automatische Tests (vorher 85), Clippy ohne Warnungen.
  - Drei Tests prüfen das Pipe-Protokoll des Helfers, auch gegen übergroße oder kaputte Nachrichten.
  - Ein Test rendert eine eigene grüne HTML-Seite über WebView2 und prüft die Farbe.
  - Ein Test fotografiert ein eigenes Testfenster ab.

## Messung

Release-Build, virtuelles Display, Fenster offen, 20 s, 5 Bilder/s.

| Inhalt | Display Engine | mit Browser-Hilfsprozessen | CPU gesamt |
|---|---|---|---|
| Webseite (eigene HTML-Uhr) | 26 MB | 216 MB | 3,1 % |
| Webseite über den Helfer | 26 MB + 5 MB Helfer | 221 MB | 3,2 % |
| Fenster spiegeln (Editor) | 36 MB | – | 0,3 % |

**Ehrlich zum Speicher:**
- Eine Webseite startet sechs WebView2-Prozesse (dazu der kleine Helfer).
- Mit 221 MB liegt das unter dem Ziel von 250 MB für Webseiten aus dem Entwurf. Sie brauchen zusammen rund 190 MB.
- Das ist der Preis eines echten Browsers.
- Es fällt nur an, solange eine Webseite läuft.
- Für einfache Anzeigen (Uhr, Sensoren) kommt in Phase 4 der eigene Theme-Editor. Der braucht keinen Browser.

## Screenshots

| | |
|---|---|
| Eigene HTML-Uhr auf dem virtuellen Display, rechts der Regler „Bilder/s“ | ![](../screenshots/phase-3/webseite.png) |
| Dialog „Webseite hinzufügen“ | ![](../screenshots/phase-3/webseite-dialog.png) |

Vom Dialog „Fenster spiegeln“ gibt es bewusst keinen Screenshot, weil er die Titel echter
offener Fenster zeigt.

## Testschritte für dich (9,2")

Vorher: Hersteller-App beenden, auch im Infobereich.

1. **Bauen und starten** wie in Teil 1.
   **Erwartet:** Unter „Hinzufügen“ stehen jetzt fünf Knöpfe, darunter „Webseite hinzufügen“
   und „Fenster spiegeln“.
2. **Webseite:** „Webseite hinzufügen“ → eine Seite eintippen, die du gern auf dem Display
   hättest (z. B. eine Uhr oder Wetterseite) → Enter → „Anzeigen“.
   **Erwartet:**
   - Die Kachel hat das Abzeichen WEB.
   - Nach 1–3 s steht die Seite auf dem Display und bewegt sich, falls sie Bewegung hat.
3. **HTML-Datei:** „Webseite hinzufügen“ → „HTML-Datei wählen …“ → eine .html-Datei wählen → „Anzeigen“.
   **Erwartet:** Die Datei läuft wie in Schritt 2. Die Kachel heißt wie die Datei.
4. **Bilder/s:** bei der Webseite rechts „Bilder/s“ auf 15 stellen → „Anzeigen“.
   **Erwartet:** Bewegung wirkt flüssiger.
   Bitte sag mir, ob 5 für dich reicht oder ob du mehr als Voreinstellung willst.
5. **Fenster:** ein Programm öffnen, z. B. den Editor → in Display Engine „Fenster spiegeln“ →
   das Fenster in der Liste anklicken → „Anzeigen“.
   **Erwartet:** Der Fensterinhalt erscheint auf dem Display. Tippst du im Editor, sieht man es
   nach Sekundenbruchteilen auch dort.
6. **Verdeckt und minimiert:** ein anderes Fenster über das gespiegelte schieben, danach das
   gespiegelte minimieren.
   **Erwartet:** Verdeckt läuft es weiter. Minimiert bleibt das letzte Bild stehen.
7. **Fenster schließen:** das gespiegelte Programm schließen.
   **Erwartet:** Display Engine meldet „Animation auf … angehalten“ mit dem Hinweis, dass das
   Fenster nicht offen ist. Das letzte Bild bleibt auf dem Display.
8. **Zurück zum Standbild:** ein Foto → „Anzeigen“.
   **Erwartet:** Das Foto steht, die Webseite oder das Fenster läuft nicht weiter.
9. **Browser ohne Adminrechte:** wieder eine Webseite anzeigen. Dann Task-Manager → „Details“ →
   Rechtsklick auf eine Spaltenüberschrift → „Spalten auswählen“ → „Mit erhöhten Rechten“ anhaken.
   **Erwartet:**
   - Zwei Zeilen `display-engine.exe`: eine mit „Ja“ (das Programm) und eine mit „Nein“ (der Helfer).
   - Alle `msedgewebview2.exe` von Display Engine stehen auf „Nein“.
   - Nach dem Wechsel auf ein Foto ist die „Nein“-Zeile von `display-engine.exe` weg.

## Was ich selbst geprüft habe und was nicht

- **Geprüft:**
  - Webseite über den Dialog hinzugefügt, mit Tastatur und Enter. Eintrag, Auswahl und Vorschau
    stimmen.
  - Wechsel zu einem Bild beendet den Browser.
  - Fenster eines echten Programms (Editor) gespiegelt, Vorschau und Kachel stimmen.
  - Webseite und Fenster laufen am virtuellen Display, Messung siehe oben.
- **Nicht geprüft:**
  - Den Fensterdialog habe ich nicht angeklickt, nur die gleiche Logik über die gespeicherte Bibliothek.
  - Seiten aus dem Internet habe ich nicht geladen, nur eigene lokale HTML-Dateien.
  - Spiele im Vollbild und Fenster mit Kopierschutz (z. B. Streaming-Videos) können schwarz bleiben.
    Das ist eine Grenze von Windows.
  - Wie es am echten 9,2" aussieht, sind deine Schritte oben.
  - Den Helfer habe ich nur aus einem Display Engine **ohne** Adminrechte gestartet, mit
    `DISPLAY_ENGINE_WEB_HELPER=1` erzwungen. Start über den Explorer, Bilder über die Pipe und
    Beenden habe ich so geprüft. Mit echten Adminrechten zeigt es Schritt 9.
  - Gefunden beim Testen: Die Claude-App ist als App-Paket installiert. Programme, die ich unter
    `AppData\Local` baue, sieht der Explorer deshalb nicht. Zum Prüfen lag eine Kopie im
    Temp-Ordner. Bei dir betrifft das nicht.
  - Webseiten und Fenster gibt es noch nicht in der Kommandozeile `de`.
