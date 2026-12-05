# Phase 8 – Neues Layout, mehrere Displays, Effekte und eigene Eigenschaften

Stand: 2026-11-29. **An dein Display habe ich nichts gesendet.** Getestet habe ich mit
virtuellen Displays (`DISPLAY_ENGINE_VIRTUAL_ONLY=1`), ohne USB- oder COM-Zugriff.

## Was jetzt geht

- **Layout wie eine Wallpaper-Bibliothek:** kleine quadratische Kacheln, Suche und Filter
  oben, Wiedergabeliste und Knöpfe unten, rechts Vorschau und Eigenschaften. Farben und
  Bedienelemente wie in SpeedScan Manager.
- **Passt es aufs Display?** Jede Kachel zeigt ein orangefarbenes Warnzeichen, wenn Seitenverhältnis
  oder Größe nicht zum gewählten Display passen. Rechts steht dann „Passt nicht“ mit beiden
  Größen. Nur dann erscheinen „Einpassen“, Zoom und Versatz. Themes und Webseiten passen sich
  selbst an und zeigen keine Warnung. Das gilt für jedes gewählte Display, nicht nur für das 9,2".
- **Neue Eigenschaften rechts:** Geschwindigkeit (GIF und Video, 25–400 %), Bildfilter
  (Graustufen, Sepia, Negativ, Warm, Kalt, Kräftig, Blass) und Spiegeln (waagerecht, senkrecht).
- **Editor: Einfach / Erweitert.** „Einfach“ zeigt nur Lage, Größe und Aussehen der Ebenen.
  „Erweitert“ zeigt zusätzlich:
  - **Effekte und Animation** je Ebene: Name, Ausblenden, Deckkraft, Drehung, Animation
    (Pulsieren, Blinken, Drehen, Laufschrift in vier Richtungen, Wackeln, Schweben, Atmen)
    mit Dauer und Stärke. Die Vorschau im Editor läuft mit.
  - **Eigene Eigenschaften** des Themes: Farbe, Schalter, Regler, Text. Eine Ebene kann ihre
    Farbe, ihren Text, ihre Sichtbarkeit oder ihre Deckkraft daraus nehmen.
- **Bibliothek:** Bei einem Theme mit eigenen Eigenschaften stehen diese rechts unter
  „Eigenschaften“ und lassen sich je Eintrag einstellen, ohne das Theme zu ändern.
  „Standardwerte“ setzt sie zurück.
- Format: siehe [detheme.md](../formats/detheme.md), Abschnitte `fx` und `properties`. Ältere
  Themes laden unverändert.
- **Video-Ebene in Themes:** Ein Theme kann jetzt Videos enthalten (`video`-Ebene, das Video
  liegt in der `.detheme`-Datei). Im Editor über „Video“ hinzufügen; die Vorschau läuft mit.
- **Konverter (.turtheme):** Das Hintergrundvideo wird gesucht und eingepackt: neben der
  Theme-Datei, in den Ordnern, die in der Datei stehen (nur lokale Laufwerke), und im Ordner
  `video\<größe>` der Hersteller-App. Rohe `.h264`-Dateien der Hersteller-App lassen sich
  nicht abspielen; dann bleibt es beim Standbild, und der Bericht sagt das.
- **Schriften mit Schnitt** wie „Yu Gothic Light“ werden jetzt gefunden, statt durch Segoe UI
  ersetzt zu werden.
- **„Gemacht für“:** Themes speichern, für welches Display sie gemacht sind. Neue Themes haben
  die volle Bildspeichergröße des gewählten Displays. Inhalte in genau dieser Größe (z. B. ein
  1920 × 480-Video oder -Theme beim 9,2″) gelten als passend und werden 1:1 gezeigt wie in der
  Hersteller-App; der Teil hinter dem Rahmen fällt weg.
- **Datumsformate wie in der Hersteller-App:** „2026-11-29“ und kurzer englischer Wochentag
  („Sun“) werden aus `.turtheme`-Dateien übernommen und stehen auch im Editor zur Wahl.
- **Text aus .turtheme wie in der Hersteller-App:** Texte aus TURZX-Themes zeichnet Display
  Engine unter Windows jetzt mit GDI+, wie die Hersteller-App. Lage, Breite und Höhe sind
  pixelgleich mit dem Vorschaubild, das die Hersteller-App in der Datei speichert.
- **Video-Zoom aus .turtheme:** Der Ausschnitt, den die Hersteller-App aus dem Video schneidet,
  wird übernommen (Video-Ebene `crop`). Bei „Call of the Night“ ist das Video so 1,16-fach
  vergrößert, oben links angelegt, wie auf dem Display mit der Hersteller-App.
- **Farbausgleich je Display** (rechte Spalte, „Farbe“ → „Farbausgleich …“): Rot, Grün, Blau,
  Sättigung und Gamma. Werte lassen sich als **Standard für das Modell** speichern; jedes
  Display dieses Modells ohne eigene Werte nutzt dann diesen Standard. „Zurücksetzen“ lässt das
  Display wieder dem Standard folgen. Die Korrektur rechnet das Programm, bevor das Bild
  gesendet wird. Die Vorschau im Programm zeigt das Bild ohne Korrektur.
  - Automatisch geht das nicht: Für diese USB-Displays ist kein Befehl bekannt, mit dem sie
    ihre Farbwerte melden (anders als Monitore über EDID). Unbekannte Befehle sende ich nicht.

## Was ich selbst geprüft habe und was nicht

- **Geprüft:** Automatische Tests (Format, Zeichnen mit Deckkraft, Ausblenden, Verknüpfungen,
  Laufschrift, Prüfung ungültiger Verknüpfungen). Screenshots im Release-Build: Bibliothek mit
  Warnzeichen und „Passt nicht“, Editor im Modus „Erweitert“ mit einer neuen
  Schalter-Eigenschaft und dem Bereich „Effekte und Animation“ einer Textebene.
- **Nicht geprüft:**
  - Die Eigenschaften eines Themes in der rechten Spalte der Bibliothek habe ich nicht im
    Fenster gesehen. Dafür muss ein Theme mit Eigenschaften über den Dateidialog gespeichert
    und hinzugefügt werden; das geht hier nicht ohne Maus und Fokus.
  - Animationen auf dem echten 9,2".
  - Farbausgleich auf dem echten 9,2" (getestet nur mit einem Test-Display im Speicher: das
    korrigierte Bild kommt dort an und wird nach einer Änderung neu gesendet).
