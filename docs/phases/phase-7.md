# Phase 7 – Weitere Displays, Testassistent, Hilfe, mehr Theme-Formate

Stand: 2026-11-29. **An dein Display habe ich nichts gesendet.** Getestet habe ich mit
virtuellen Displays (`DISPLAY_ENGINE_VIRTUAL_ONLY=1`), ohne USB- oder COM-Zugriff.

## Was jetzt geht

- **Treiber für weitere Displays – alle ungeprüft.** Geschrieben nach den Quellen von
  turing-smart-screen-python und thermalright-trcc-linux (beide GPL-3.0). Code ist nicht
  übernommen. Kein einziges dieser Geräte war hier angeschlossen.

  | Modell | Anschluss | Erkennung |
  |---|---|---|
  | Turing Smart Screen 3,5" (Rev. A) | COM-Port | 1A86:5722, Seriennummer `USB35INCHIPSV2` |
  | XuanFang 3,5" (Rev. B) | COM-Port | 1A86:5722, Seriennummer `2017-2-25` |
  | Turing 2,1" / 5" / 8,8" (Rev. C) | COM-Port | Seriennummer `CT21INCH`, `USB7INCH`, `CT88INCH` |
  | Kipye Qiye 3,5" (Rev. D) | COM-Port | 454D:4E41 |
  | WeAct Studio 3,5" und 0,96" | COM-Port | 1A86:FE0C, Seriennummer `AB…` bzw. `AD…` |
  | Thermalright Grand Vision 480 × 480 | USB | 87AD:70DB |

  - Gesendet werden nur Bild, Ausrichtung und Helligkeit, mit festen Befehlen aus den Quellen.
    Firmware-, Speicher- oder unbekannte Befehle gibt es nicht.
  - Ungeprüfte Modelle beschreibt Display Engine erst, wenn du zustimmst (wie bisher).
  - Seriell geht nur im Programm. `de show` und die anderen direkten Befehle bleiben TURZX.
  - `de devices` listet jetzt auch COM-Ports mit passender Kennung.
- **Bewusst nicht eingebaut**, weil die Quellen dafür nicht reichen oder es riskant wäre:
  - Thermalright über Massenspeicher-Befehle (87CD:70DB, 0402:3922).
  - Thermalright-HID 0416:5302 (Größe erst nach dem Handshake bekannt), 0418:5303/5304,
    0416:5406, 0416:5408/5409 (die Quellen widersprechen sich bei den Endpunkten).
  - BeadaPanel (keine Quelle).
  - Turing-Geräte mit USB-Kennung 1CBE laufen schon über den TURZX-Treiber.
  - Rev.-C-Geräte, die beim Suchen schon „wach“ sind, erscheinen als unbekannt.
- **Testassistent** (Reiter „Geräte“ → „Testassistent“ an jedem Display):
  - Drei Schritte: Farbbild, Linealbild, Helligkeit dunkel/hell. Bei jedem Schritt wählst du,
    was du siehst. Dauert etwa eine Minute.
  - Danach zeigt das Display wieder, was es vorher gezeigt hat, auch eine laufende Playlist.
    Die Helligkeit wird zurückgestellt.
  - Am Ende ein Bericht mit Modell, USB-Kennung, Firmware und deinen Antworten. Keine
    Seriennummer, kein Nutzername, keine Pfade. „Bericht speichern“ legt eine `.md`- und eine
    `.json`-Datei unter `Dokumente\Display Engine\Berichte` ab.
  - „Auf GitHub melden“ öffnet eine vorausgefüllte Meldung im Browser; abschicken musst du
    selbst. Ziel ist github.com/VeridonNetzwerk/display-engine.
- **Rundgang:** Beim ersten Start fünf kurze Hinweise (Willkommen, Bibliothek, Anzeigen,
  Editor und Konverter, Geräte). Er wechselt dabei die Reiter. Später wieder über das
  Fragezeichen oben rechts → „Rundgang starten“.
- **Hilfe:** Fragezeichen oben rechts. Acht Themen: Erste Schritte, Bibliothek, Displays,
  Playlists und Profile, Editor, Konverter, Geräte und Sicherheit, Kommandozeile. Deutsch und
  Englisch.
- **Konverter liest zwei neue Formate:**
  - libre-panel `theme.json` (Datei oder Ordner).
  - Bezel `.bezeltheme` (Zip) oder dessen `theme.json`.
  - Alle 138 Beispiel-Themes von libre-panel und alle 6 von Bezel lassen sich lesen. Was wie
    umgerechnet wird und was verloren geht: [import.md](../formats/import.md).
  - Viel geht bei libre-panel verloren, weil dessen Themes oft aus Sonderelementen bestehen
    (Module, Wetter, Medien, Spiele-Berichte), die Display Engine nicht hat. Der Bericht sagt
    das je Element.
- **Tests:** 168 automatische Tests (vorher 149), Clippy ohne Warnungen. Neu sind unter anderem:
  - Befehle der seriellen Treiber gegen die Quellen; falsche Größe, fehlende Antwort und
    Helligkeit über 100 werden abgelehnt
  - Zuordnung von COM-Ports zu Modellen über Seriennummer
  - Bericht des Testassistenten (Markdown, GitHub-Adresse, keine Seriennummer)
  - Import libre-panel und Bezel, Zip mit `../`-Namen, Pfade außerhalb des Theme-Ordners

## Screenshots

| | |
|---|---|
| Rundgang beim ersten Start | ![](../screenshots/phase-7/rundgang.png) |
| Rundgang, letzter Schritt: Geräte mit „Testassistent“ | ![](../screenshots/phase-7/rundgang-geraete.png) |
| Testassistent, erster Schritt | ![](../screenshots/phase-7/testassistent-frage.png) |
| Testassistent, Ergebnis | ![](../screenshots/phase-7/testassistent-ergebnis.png) |
| Hilfe | ![](../screenshots/phase-7/hilfe.png) |

## Testschritte für dich (9,2")

Vorher: Hersteller-App beenden, auch im Infobereich.

1. **Bauen:** `cargo build --release`.
2. **Rundgang:** In `%APPDATA%\Display Engine\settings.toml` gibt es noch kein `tour_done`,
   also kommt er beim nächsten Start von selbst. `display-engine.exe` starten.
   **Erwartet:** Unten in der Mitte „Willkommen bei Display Engine 1/5“. „Weiter“ wechselt bis
   zu „Geräte 5/5“ und dabei die Reiter. „Los geht's“ schließt ihn. Beim nächsten Start kommt
   er nicht wieder.
3. **Testassistent am echten Display:** Reiter „Geräte“ → bei deinem TURZX 9,2" (nicht dem
   virtuellen) „Testassistent“ → „Test starten“.
   **Erwartet:** Dein 9,2" zeigt das Farbbild. Wähle, was du siehst, dann „Weiter“.
4. **Lineal:** **Erwartet:** Dein 9,2" zeigt das Linealbild. Wähle, was du siehst. Wenn etwas
   fehlt, notiere die Zahl, bei der das Bild aufhört.
5. **Helligkeit:** Ein paarmal zwischen „Dunkel“ und „Hell“ wechseln.
   **Erwartet:** Das Display wird deutlich dunkler und heller. Antwort wählen → „Fertig“.
6. **Zurück:** **Erwartet:** Dein 9,2" zeigt wieder, was vorher lief (auch eine Playlist), mit
   der alten Helligkeit. Die Übersicht zeigt „3 / 3“, wenn alles gepasst hat.
7. **Bericht:** Eine Anmerkung eintippen → „Bericht speichern“ → „Ordner öffnen“.
   **Erwartet:** Zwei Dateien `geraetetest-turzx-9.2-usb-….md` und `.json`. In beiden steht
   keine Seriennummer und kein Nutzername. Danach „Auf GitHub melden“.
   **Erwartet:** Der Browser öffnet eine neue Meldung im Projekt mit dem Bericht. Wenn alles
   „3 / 3“ war, trage ich das 9,2" danach als bestätigt ein.
8. **Hilfe:** Fragezeichen oben rechts → jedes Thema einmal anklicken → oben rechts im Zahnrad
   die Sprache auf Englisch → Hilfe erneut öffnen.
   **Erwartet:** Alle Texte da, auf Englisch übersetzt.
9. **Optional – libre-panel-Theme:** Falls du ein Theme von libre-panel hast: Reiter
   „Konverter“ → „Öffnen“ → dessen `theme.json`.
   **Erwartet:** Vorschau und Bericht. Was fehlt, steht als „verloren“ mit Grund da.

## Was ich selbst geprüft habe und was nicht

- **Geprüft** (Release-Build, virtuelle Displays):
  - Rundgang alle fünf Schritte und Abschluss.
  - Testassistent auf dem virtuellen 9,2": alle drei Schritte, Ergebnis „3 / 3“. Danach lief
    die Playlist auf dem virtuellen Display weiter.
  - Hilfe öffnen.
  - Import aller Beispiel-Themes von libre-panel (138) und Bezel (6) per Test.
  - Die seriellen Treiber und der Thermalright-Treiber nur mit nachgebauten Antworten im
    Test, nicht an Geräten.
- **Nicht geprüft:**
  - **Alle neuen Treiber** (Turing Rev. A–D, WeAct, Thermalright). Hier gibt es kein
    solches Gerät und keinen COM-Port. Auch die COM-Port-Suche selbst lief nur ohne Treffer.
  - „Bericht speichern“ habe ich nicht angeklickt, damit nichts in deinem Dokumente-Ordner
    landet. Gespeichert wird mit derselben Funktion wie im Test.
  - „Auf GitHub melden“ habe ich nicht angeklickt (öffnet deinen Browser). Die Adresse ist
    per Test geprüft.
  - Der Testassistent am echten 9,2" (Schritte 3–7).
  - Der Konverter-Reiter mit einem libre-panel- oder Bezel-Theme von Hand (der Dateidialog
    braucht Maus und Fokus). Der Import selbst ist per Test geprüft.
