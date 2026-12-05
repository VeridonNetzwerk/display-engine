# Phase 6 – Mehrere Displays, Playlists, Profile, Autostart

Stand: 2026-11-29. **An dein Display habe ich nichts gesendet.** Getestet habe ich mit zwei
virtuellen Displays gleichzeitig (9,2" und 1,6"), ohne USB-Zugriff.

## Was jetzt geht

- **Mehrere Displays gleichzeitig:**
  - Jedes Display zeigt sein eigenes Bild, Video, Theme oder seine eigene Playlist. Helligkeit
    und Einbaulage gelten je Display. Oben rechts wählst du, welches du gerade bearbeitest.
  - **Virtuelle Displays** gibt es jetzt mehrere (bis zu 4), auch mehrmals dasselbe Modell:
    Reiter „Geräte“ → „Virtuelles Display hinzufügen“ → Modell wählen. Jedes virtuelle Display
    hat dort „Entfernen“.
  - Nach einem Neustart zeigt jedes Display wieder, was es vorher gezeigt hat, auch eine
    laufende Playlist.
- **Playlists** (Bibliothek, linke Spalte unten):
  - „Neue Playlist“ legt eine an und nimmt die gewählte Kachel gleich mit.
  - In der Playlist: Kachel anklicken → „Gewählte hinzufügen“. Je Eintrag Dauer mit − und +
    (5 s bis 24 h), Reihenfolge mit ↑ ↓, Entfernen mit ×. Name direkt im Feld ändern,
    „Zufällig“ mischt die Reihenfolge (nie derselbe Eintrag zweimal hintereinander).
  - „Abspielen“ startet sie auf dem oben gewählten Display. Unten rechts in der Fußleiste:
    zurück, Pause, weiter, Stopp. Der laufende Eintrag ist in der Liste markiert.
  - Ein einzelnes Bild mit „Anzeigen“ beendet die Playlist auf diesem Display.
  - Fehlt eine Datei, ist der Eintrag rot markiert. Für seine Dauer bleibt das vorige Bild
    stehen, dann geht es weiter.
- **Profile** (Zahnrad → Einstellungen):
  - „Jetzigen Stand speichern“ merkt sich für jedes Display den Inhalt (Bild oder Playlist)
    und die Helligkeit.
  - „Anwenden“ stellt alles wieder her. Displays, die gerade fehlen, bekommen ihren Inhalt,
    sobald sie wieder da sind.
  - Mit Uhrzeit (z. B. `19:30`, Enter) wird ein Profil täglich automatisch angewendet. War das
    Programm zur Uhrzeit aus, passiert nichts nachträglich.
  - Auch im Infobereich: Rechtsklick → Profile.
- **Autostart** (Einstellungen → „Mit Windows starten“):
  - Legt in der Aufgabenplanung die Aufgabe „Display Engine“ an: bei Anmeldung, mit höchsten
    Rechten, startet im Infobereich. So kommt beim Anmelden keine UAC-Abfrage.
  - Ausschalten löscht genau diese Aufgabe.
- **Kommandozeile steuert das laufende Programm** (`de.exe`, ohne Adminrechte):

  | Befehl | Was er tut |
  |---|---|
  | `de status [--json]` | alle Displays mit Nummer, Inhalt, Helligkeit |
  | `de library [--json]` | Bibliothek mit Nummern |
  | `de put <nr, name oder datei> [--on <display>]` | auf ein Display bringen; eine neue Datei wird dabei in die Bibliothek aufgenommen |
  | `de light <0–100> [--on <display>]` | Helligkeit |
  | `de playlist list` · `play <name>` · `next` · `prev` · `pause` · `resume` · `stop` | Playlists |
  | `de profile list` · `apply <name>` · `save <name>` | Profile |
  | `de autostart [on\|off]` | Autostart abfragen oder schalten |
  | `de open [seite]` | Fenster öffnen |

  - `--on` nimmt die Nummer aus `de status`, die Kennung oder einen Teil des Namens („1,6“).
    Ohne `--on` gilt das im Fenster gewählte Display.
  - Läuft das Programm nicht, starten steuernde Befehle es im Infobereich (Windows fragt dann
    einmal per UAC). `status`, `library` und die Listen starten nichts.
  - Fehler enden mit Exit-Code 1 und einer klaren Meldung, z. B. „Kein Display passt zu „7“.“
  - Verbindung: eine Named Pipe nur für deinen Windows-Nutzer, nicht übers Netz erreichbar.
    Das Programm kennt nur die Befehle oben; beliebige Befehle oder Bytes gibt es nicht.
  - Die bisherigen Befehle `de show`, `de brightness` und `de play` sprechen weiterhin direkt
    mit dem Gerät und gehen nur, wenn das Programm nicht läuft.
- **Tests:** 149 automatische Tests (vorher 136), Clippy ohne Warnungen. Neu sind unter anderem:
  - Playlists, Profile mit Uhrzeiten (auch über Mitternacht)
  - Pipe hin und zurück
  - drei virtuelle Displays parallel mit dem echten Backend
  - Aufgaben-XML für den Autostart
  - die Übersetzungsprüfung sucht jetzt auch in Unterordnern

## Messung

Release-Build, zwei virtuelle Displays, auf dem 9,2" läuft eine Playlist mit Wechsel alle 5 s,
das 1,6" zeigt ein Bild, je 20 s:

| Zustand | RAM | CPU (ganzer PC) |
|---|---|---|
| Nur Infobereich | 31 MB | 0,02 % |
| Fenster offen | 42 MB | – |

- **`de put` bei geschlossenem Programm:** Programm starten, verbinden und Bild zeigen dauerte
  0,9 s.
- **Ein einzelner Befehl bei laufendem Programm:** 50–62 ms, samt Start von `de.exe`.

## Screenshots

| | |
|---|---|
| Bibliothek mit offener Playlist, unten rechts die Steuerung | ![](../screenshots/phase-6/playlist.png) |
| Geräte: zwei virtuelle Displays, darunter „Virtuelles Display hinzufügen“ | ![](../screenshots/phase-6/geraete.png) |
| Einstellungen: Autostart und Profile | ![](../screenshots/phase-6/einstellungen.png) |

## Testschritte für dich (9,2")

Vorher: Hersteller-App beenden, auch im Infobereich.

1. **Bauen:** `cargo build --release`.
2. **Zweites Display:** `display-engine.exe` starten → Reiter „Geräte“ → „Virtuelles Display
   hinzufügen“ → „TURZX 1,6" USB“ → „Hinzufügen“.
   **Erwartet:** Dein echtes 9,2" und zwei virtuelle Displays stehen in der Liste.
3. **Drei Displays, drei Inhalte:** Oben rechts dein echtes 9,2" wählen → Bild anzeigen.
   Dann das virtuelle 9,2" wählen → ein anderes Bild, dann das 1,6" → ein drittes.
   **Erwartet:** Dein 9,2" behält sein Bild, während du die anderen änderst. Die Fußleiste
   nennt jeweils, was das gewählte Display zeigt.
4. **Playlist:** Bibliothek → „Neue Playlist“ → drei Kacheln hinzufügen → jede Dauer mit −
   auf 10 s → oben rechts dein echtes 9,2" wählen → „Abspielen“.
   **Erwartet:** Dein 9,2" wechselt alle 10 s das Bild, die Liste markiert den laufenden
   Eintrag, unten rechts steht „Playlist … 1/3“.
5. **Steuerung:** unten rechts Pause, dann Weiter.
   **Erwartet:** Pause hält das Bild an (gelb „Angehalten“), Weiter springt sofort zum nächsten.
6. **Kommandozeile ohne Adminrechte:** normale Konsole (nicht „Als Administrator“) im Ordner
   `target\release`:
   `.\de.exe status`, dann `.\de.exe playlist next --on 1`, dann `.\de.exe light 30 --on 1`.
   **Erwartet:** Die Liste aller Displays. Danach wechselt dein 9,2" zum nächsten Bild und wird
   dunkler. **Das ist der wichtigste Schritt:** Ich konnte nur ohne Adminrechte testen. Bitte
   sag mir, falls hier „läuft nicht“ oder „Zugriff verweigert“ kommt.
7. **Neustart:** Infobereich → Beenden, Programm neu starten.
   **Erwartet:** Die Playlist läuft auf deinem 9,2" weiter, die virtuellen Displays zeigen ihre
   Bilder.
8. **Profil:** Zahnrad → „Name, z. B. Abend“ eingeben → „Jetzigen Stand speichern“. Dann auf
   dem 9,2" ein einzelnes Bild anzeigen. Danach Rechtsklick aufs Symbol im Infobereich →
   Profile → „Abend“.
   **Erwartet:** Die Playlist läuft wieder, Helligkeiten wie vorher.
9. **Uhrzeit:** Im Profil bei „hh:mm“ die nächste volle Minute eintragen, Enter. Vorher etwas
   anderes anzeigen.
   **Erwartet:** Zur eingestellten Minute schaltet das Profil von selbst um.
10. **Autostart:** Zahnrad → „Mit Windows starten“ einschalten. Abmelden, anmelden.
    **Erwartet:**
    - Keine UAC-Abfrage beim Anmelden, das Symbol ist im Infobereich, dein 9,2" zeigt wieder
      seinen Inhalt.
    - In der Aufgabenplanung steht die Aufgabe „Display Engine“.
    - Ausschalten entfernt sie wieder.
11. **Datei per Kommandozeile:** `.\de.exe put C:\Pfad\zu\einem\bild.png --on 1`.
    **Erwartet:** Das Bild erscheint auf dem 9,2" und steht danach in der Bibliothek.

## Was ich selbst geprüft habe und was nicht

- **Geprüft** (Release-Build, zwei virtuelle Displays, Programm ohne Adminrechte):
  - Virtuelles Display hinzufügen: erscheint sofort und bleibt nach dem Neustart.
  - Je Display eigener Inhalt und eigene Helligkeit, per Fenster und per `de put`/`de light`.
  - Playlist anlegen, Einträge hinzufügen, Zeiten ändern, abspielen. Sie wechselt im Takt;
    Pause, Weiter und Stopp gehen in der Fußleiste und per `de playlist`.
  - Profil speichern und anwenden, per `de profile` und in den Einstellungen.
  - Zeitprofil: zur eingestellten Minute von selbst umgeschaltet. Falsche Uhrzeit (25:00)
    wird abgewiesen.
  - Neustart: Playlist und Bilder kamen wieder.
  - `de put` bei geschlossenem Programm startet es (im Test mit
    `DISPLAY_ENGINE_VIRTUAL_ONLY=1`, damit es USB nicht anfasst).
  - Fehlermeldungen für unbekannte Displays, Einträge und Profile.
- **Nicht geprüft:**
  - **Pipe zwischen Programm mit Adminrechten und `de.exe` ohne.** Die Freigabe gilt für deinen
    Nutzer, also für beide. Gelaufen ist das aber nur ohne Adminrechte auf beiden Seiten
    (Schritt 6).
  - **Autostart-Aufgabe:** Ich habe auf diesem PC keine Aufgabe angelegt, um nichts an deinem
    System zu ändern. Geprüft sind nur das Aufgaben-XML (Test) und die Abfrage, ob es die
    Aufgabe gibt (Schritt 10).
  - Die UAC-Abfrage, wenn `de.exe` das Programm startet.
  - Das Profil-Untermenü im Infobereich habe ich nicht von Hand angeklickt.
  - Ein echtes Display zusammen mit virtuellen (Schritte 3–4).
