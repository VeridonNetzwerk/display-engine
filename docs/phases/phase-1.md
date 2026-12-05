# Phase 1 – TURZX über USB

Stand: 2026-11-28 · **Ich habe noch nichts an dein Display gesendet.** Ich habe es nur in der
USB-Liste gelesen (`devices`). Alle Schritte, die das Display beschreiben, führst du aus.

## Was jetzt geht

- **USB-Zugriff** über WinUSB (nusb), ohne eigenen Treiber. Windows hat dein 9,2" (1cbe:0092) schon richtig eingebunden.
- **TURZX-Protokoll**, nur mit erlaubten Befehlen:
  - Hallo (10), Helligkeit (14), JPEG (101), PNG-Overlay (102).
  - Firmware-, Speicher- und Rohbefehle gibt es im Code gar nicht. Ein Rust-Enum lässt nur diese vier zu.
- **Bildkodierung:**
  - Normal wird ein RGBA-PNG gesendet.
  - Ist es zu groß (mehr als 950 000 Byte, z. B. ein Foto), geht einmal ein durchsichtiges PNG hin, damit die Ebene leer ist.
  - Danach kommt ein JPEG mit 4:4:4 Farbauflösung, Qualität 90 → 45, 464 Pixel breit.
- **Kommandozeile:**
  - `devices`: Liste der angeschlossenen Displays. Hinweis, wenn die Hersteller-App läuft.
  - `show … --device`: Bild auf das echte Display.
  - `brightness 0–100 --device`: Helligkeit.
  - `testpattern lineal|farben`: Testbilder, auch virtuell.
  - `play … --device`: hält ein Bild und sendet nach Ab- und Anstecken automatisch neu.
- **Zustimmung bei ungeprüften Modellen:**
  - Ohne `--allow-unverified` sendet Display Engine nichts an ein ungeprüftes Modell.
  - Die Zustimmung wird je Seriennummer in `%APPDATA%\Display Engine\consent.toml` gespeichert.
  - Dein 9,2" ist „extern bestätigt“ und braucht das nicht.
- **Unbekannte Geräte** mit TURZX-Kennung werden nur aufgelistet, nie beschrieben.
- **Tests:** 45 automatische Tests. Sie prüfen das Protokoll Byte für Byte gegen die Beispiele aus den Quellen und mit einem nachgebauten Gerät. Clippy meldet keine Warnungen.
- **Messung** siehe [measurements.md](../measurements.md): unter 10 MB RAM, Kodierung inklusive.

## Was ich gesehen habe (nur gelesen)

```
Gerät                USB-ID     Modell                 Status
1838a627ea9c8204     1cbe:0092  turzx-9.2-usb          extern bestätigt

Hinweis: TURZX.exe läuft. Die Hersteller-App belegt das Display; bitte vorher beenden.
```

## Screenshots (virtuelles Display)

| | |
|---|---|
| `testpattern farben --rotate 90`: Ecken rot/grün/blau/gelb, Pfeil zeigt nach oben, oben der verdeckte Streifen | ![](../screenshots/phase-1/farben-quer.png) |
| `testpattern farben` hochkant | ![](../screenshots/phase-1/farben-hoch.png) |
| `testpattern lineal` in der Vorschau; die Messzone liegt im schraffierten, verdeckten Bereich | ![](../screenshots/phase-1/lineal.png) |

Die Vorschau schraffiert den Bereich, den laut Quellen der Rahmen verdeckt. Genau dort misst das Lineal.
Auf dem echten Display zeigt sich, wie viel davon tatsächlich zu sehen ist.

## Testschritte für dich (9,2")

Die Kommandozeile heißt seit Phase 2 `de.exe` (vorher `display-engine.exe`). Alle Befehle im Projektordner in PowerShell. Kurz: `$de = "target\release\display-engine.exe"`.

1. **Bauen:** `cargo build --release`
2. **Hersteller-App beenden:** TURZX auch im Infobereich (Pfeil unten rechts) schließen.
   Danach `& $de devices`.
   **Erwartet:** Dein Display steht in der Liste, der Hinweis auf TURZX.exe fehlt.
   Steht er noch da, läuft die App weiter (z. B. im Task-Manager beenden).
3. **Erstes Bild, Lineal:** `& $de testpattern lineal --device`
   **Erwartet:**
   - Ausgabe „Gezeigt auf TURZX 9,2" USB (…, Firmware …)“.
   - Auf dem Display ein weißes 10-px-Gitter.
   - An einem Rand cyan-gelbe Streifen und senkrechte Zahlen 440, 450, 460, 470.

   **Bitte melden:**
   - die Firmware-Angabe aus der Ausgabe
   - welche Zahlen am Rand noch ganz zu sehen sind
   - ob die magentafarbene letzte Spalte sichtbar ist

   Am besten mit einem Handyfoto des Randes, nah herangezoomt. Daraus bestimme ich die echte sichtbare Breite; die Quellen sagen 462.
4. **Farben und Drehung quer:** `& $de testpattern farben --device --rotate 90`
   **Erwartet:**
   - Das Display quer gehalten zeigt oben links Rot, oben rechts Grün, unten links Blau und unten rechts Gelb.
   - Der weiße Pfeil zeigt nach oben.
   - Vier Verläufe von dunkel nach hell.

   Stimmen die Ecken nicht, melde, wo welche Farbe sitzt. Dann ist die Drehrichtung anders als in den Quellen.
5. **Foto (JPEG-Weg):** `& $de show C:\Pfad\zu\foto.jpg --device --rotate 90`
   **Erwartet:** Das Foto erscheint scharf, ohne Streifen oder Farbverschiebung.
   Ist das Display schwarz oder das Bild verschoben, bitte melden. Das wäre der JPEG-Ersatzweg; Befehl 110 habe ich bewusst noch nicht eingebaut.
6. **Helligkeit:** `& $de brightness 20 --device`, dann `& $de brightness 100 --device`
   **Erwartet:** Das Display wird deutlich dunkler, danach wieder hell. Das Bild bleibt stehen.
7. **Ab- und Anstecken:** `& $de play C:\Pfad\zu\foto.jpg --device --rotate 90`
   **Erwartet:** „Läuft auf …“.
   - USB-Kabel abziehen, ein paar Sekunden warten. **Erwartet:** „Display getrennt …“.
   - Wieder einstecken. **Erwartet:** innerhalb von etwa 5 s „Wieder verbunden, Bild erneut gesendet.“ und das Foto ist wieder da.
   - Strg+C beendet.
8. **Fehler, wenn belegt:** Hersteller-App starten, dann `& $de testpattern farben --device`.
   **Erwartet:** Eine deutsche Meldung, dass das Display belegt ist, mit dem Hinweis „Gerade läuft: TURZX.exe“. Kein Absturz.

Wenn etwas anders aussieht: Ausgabe kopieren und ein Foto vom Display schicken. Bitte nichts
weiter versuchen. Display Engine sendet ohnehin nur die vier erlaubten Befehle.

## Offen

- Sichtbare Breite (462?) und Drehrichtung erst nach Schritt 3/4 sicher. Danach setze ich den Status
  im Katalog auf „bestätigt“.
- Video (Phase 3) und ggf. ein einmaliger, angekündigter Test von Befehl 110.
