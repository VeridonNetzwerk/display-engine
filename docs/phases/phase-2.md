# Phase 2 – Oberfläche

Stand: 2026-11-28 · Das Programm hat ein eigenes Fenster und ein Symbol im Infobereich.
**Ich habe nichts an dein Display gesendet.** Ich habe es nur in der Geräteliste gelesen.

## Was jetzt geht

- **Fenster `display-engine.exe`** im Stil des Entwurfs. Es ist dunkel und hat oben Reiter, links Filter, in der Mitte Kacheln und rechts Vorschau und Einstellungen.
  - Reiter: Bibliothek, Editor („bald“), Konverter („bald“) und Geräte.
  - Die Kommandozeile heißt jetzt `de.exe`.
- **In 3 Klicks aufs Display:**
  1. Das Display ist schon gewählt, wenn nur eines da ist.
  2. Kachel anklicken.
  3. „Anzeigen“ klicken. Ein Doppelklick auf die Kachel geht direkt.
- **Bibliothek:**
  - Bilder oder ganze Ordner hinzufügen.
  - Kacheln im Seitenverhältnis deines Displays.
  - Suche und Filter Quer/Hoch.
  - Fehlende Dateien werden als „Datei fehlt“ markiert.
- **Echte Vorschau:** Es ist genau das Bild, das ans Display geht. Der vom Rahmen verdeckte Streifen ist schraffiert, die Helligkeit wird mit angezeigt.
- **Je Bild:** Füllen, Ganz zeigen oder Strecken, Zoom, Versatz und Zurücksetzen.
- **Je Display:** Einbaulage (0/90/180/270°) und Helligkeit, die sofort am Gerät wirkt.
- **Display-Auswahl oben rechts** mit Status:
  - grün: bereit
  - cyan: virtuell
  - gelb: Hersteller-App belegt es, oder eine Zustimmung fehlt
- **Geräte-Seite:**
  - Prüfstatus jedes Modells und Kennung.
  - Verbunden ja/nein, mit Firmware.
  - Knöpfe „Lineal zeigen“ und „Farbbild zeigen“.
  - Zustimmung für ungeprüfte Modelle.
  - Warnung, wenn die Hersteller-App läuft.
- **Leer- und Fehlerzustände:**
  - Leere Bibliothek.
  - Kein Display, mit 3 Prüfschritten und dem virtuellen Display.
  - Nichts passt zu den Filtern.
  - Belegt, getrennt, Senden fehlgeschlagen, Datei fehlt.

  Jeder dieser Zustände sagt im Klartext, was los ist, und hat einen Knopf dafür. Technische Details lassen sich aufklappen.
- **Wiederverbinden:** Display Engine sucht alle 2 s nach Displays. Nach dem Wiederanstecken kommen Bild und Helligkeit von selbst zurück.
- **Beim Start** bekommt jedes Display wieder sein letztes Bild, bei ungeprüften Modellen nur mit Zustimmung.
- **Infobereich:**
  - Linksklick öffnet das Fenster.
  - Rechtsklick zeigt ein Menü mit Status, Öffnen, Helligkeit (10–100 %) und Beenden.
  - Schließen des Fensters gibt es ganz frei. Das Display behält sein Bild.
- **Nur eine Instanz:** Ein zweiter Start holt das vorhandene Fenster nach vorn.
- **Sprachen Deutsch und Englisch** über die Einstellungen (Regler-Symbol oben rechts), sofort umgeschaltet.
  - Die Texte stehen in `crates/de-ui/lang/de.json` und `en.json`.
  - Ein Test prüft, dass jeder benutzte Text in beiden Sprachen da ist.
- **Adminrechte:** Der Release-Build fragt beim Start nach Adminrechten, wie gewünscht.
- **Einstellungen** liegen in `%APPDATA%\Display Engine` (`settings.toml`, `library.toml`, `consent.toml`). Eine kaputte Datei wird beiseitegelegt, nie gelöscht.
- **Tests:** 63 automatische Tests, Clippy ohne Warnungen.

## Messung (Release, 30 s je Zustand)

| Zustand | Ziel | Ergebnis |
|---|---|---|
| Fenster offen, Leerlauf | ≤ 150 MB, ≤ 0,5 % | **21 MB**, 0,00 % |
| Fenster geschlossen, nur Infobereich | ≤ 20 MB, ≤ 0,05 % | **12 MB**, 0,00 % |

Mit Grafikkarten-Zeichnung (OpenGL) waren es 134 MB und 94 MB. Der Grafiktreiber bleibt auch nach
dem Schließen im Speicher. Darum zeichnet Display Engine das Fenster jetzt selbst (Software).
Das reicht für dieses Fenster gut und kostet im Leerlauf keine CPU.

## Screenshots

| | |
|---|---|
| Bibliothek. Das letzte Bild ist wieder auf dem (virtuellen) Display. Rechts die echte Vorschau mit verdecktem Streifen. | ![](../screenshots/phase-2/bibliothek.png) |
| Geräte. Dein 9,2" wird erkannt, die Hersteller-App läuft. Oben rechts gelb: „Hersteller-App belegt es“. | ![](../screenshots/phase-2/geraete.png) |
| Einstellungen | ![](../screenshots/phase-2/einstellungen.png) |
| Leere Bibliothek | ![](../screenshots/phase-2/leer.png) |
| Englisch | ![](../screenshots/phase-2/englisch.png) |

Die Bilder in den Screenshots habe ich selbst erzeugt (Farbverläufe und Formen).

## Testschritte für dich (9,2")

1. **Bauen:** `cargo build --release`.
   Dann `target\release\display-engine.exe` starten.
   **Erwartet:** Windows fragt nach Adminrechten. Danach öffnet sich das Fenster, und unten rechts im Infobereich ist das Symbol.
2. **Lass die Hersteller-App erst noch laufen.**
   **Erwartet:**
   - Oben rechts steht dein 9,2" mit gelbem Punkt und „Hersteller-App belegt es“.
   - Auf der Seite **Geräte** steht eine gelbe Warnung.
3. **Hersteller-App beenden**, auch im Infobereich.
   **Erwartet:** Nach höchstens 2 Sekunden wird der Punkt grün und es steht „Bereit“ da.
4. **Bilder hinzufügen:** links auf „Bilder hinzufügen“ und ein paar Fotos wählen.
   **Erwartet:** Kacheln erscheinen, das erste Bild ist ausgewählt, und rechts ist die Vorschau.
5. **Drei Klicks:** eine Kachel anklicken, dann „Anzeigen“.
   **Erwartet:**
   - Das Bild ist auf dem Display.
   - Die Kachel trägt „AUF DEM DISPLAY“.
   - Unten steht „Gezeigt auf TURZX 9,2" USB“.
6. **Doppelklick** auf eine andere Kachel.
   **Erwartet:** Sie ist sofort auf dem Display.
7. **Einbaulage:** unter „Display“ zwischen 90° und 270° wechseln und jeweils „Anzeigen“ klicken.
   **Erwartet:** Bei einer der beiden steht das Bild richtig herum. Bitte melde mir, welche es bei deinem Einbau ist.
8. **Helligkeit:** den Regler bewegen.
   **Erwartet:** Das Display wird sofort dunkler oder heller. Danach auch im Infobereich per Rechtsklick → Helligkeit → 25 % probieren.
9. **Fenster schließen** (X).
   **Erwartet:**
   - Das Display zeigt weiter sein Bild, und das Symbol im Infobereich bleibt.
   - Im Task-Manager (Details) braucht `display-engine.exe` etwa 12 MB.
   - Ein Linksklick auf das Symbol öffnet das Fenster wieder.
10. **Ab- und Anstecken:** das USB-Kabel ziehen und nach ein paar Sekunden wieder einstecken.
    **Erwartet:** Nach 2–4 s ist das Bild von selbst wieder da.
11. **Belegt:** die Hersteller-App starten und dann bei Display Engine auf „Anzeigen“ klicken.
    **Erwartet:** Ein gelber Hinweis „… ist belegt“ mit „Erneut versuchen“. Nach dem Beenden der Hersteller-App klappt „Erneut versuchen“.
12. **Sprache:** Einstellungen (Regler-Symbol oben rechts) → English.
    **Erwartet:** Alles ist sofort auf Englisch, auch das Menü im Infobereich.
13. **Zweiter Start:** `display-engine.exe` noch einmal starten.
    **Erwartet:** Es kommt kein zweites Symbol. Das vorhandene Fenster kommt nach vorn.
14. **Neustart:** im Infobereich auf Beenden klicken und das Programm wieder starten.
    **Erwartet:** Dein letztes Bild ist kurz nach dem Start wieder auf dem Display.

Falls etwas anders ist, reicht ein Screenshot oder ein Handyfoto und die Nummer des Schritts.

## Was ich selbst geprüft habe und was nicht

- **Geprüft:**
  - Start, Bibliothek, Vorschau, Geräte-Liste, Einstellungen, Leerzustand und Englisch, per Screenshot.
  - Das letzte Bild kommt beim Start wieder auf das virtuelle Display.
  - Speicher und CPU (Tabelle oben).
  - Engine-Logik (Senden, Wiederverbinden, Zustimmung, belegt, unbekanntes Gerät) mit Tests.
- **Nicht geprüft:**
  - Durchgeklickt habe ich das Fenster nicht. Ich habe es nur gestartet und abfotografiert.
  - Alles am echten Display gehört zu deinen Schritten oben.

## Offen

- Ziehen und Ablegen von Dateien ins Fenster fehlt noch. Mit Adminrechten blockiert Windows das ohnehin teilweise, dafür gibt es die Knöpfe.
- Autostart kommt in Phase 6.
- Der Messwert „Start bis erstes Bild ≤ 1,5 s“ geht nur am echten Gerät (Schritt 14).
