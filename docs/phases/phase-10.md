# Phase 10 – Ausrichtung aus dem Theme, bessere TURZX-Umwandlung, schneller, eine Lizenz

Stand: 2026-12-01. **An dein Display habe ich nichts Neues gesendet.** Es gibt keine neuen
Gerätebefehle.

## Was sich geändert hat

- **Die Ausrichtung bestimmt der Inhalt.** Die Einstellung „Einbau“ (0/90/180/270°) ist weg.
  Ein quer angelegtes Theme oder Video läuft quer, ein hochkantes hochkant
  (`de_render::rotation_for`). Webseiten werden quer gezeichnet. Spiegeln bleibt einstellbar.
- **Videos können gedreht werden:** `rotate` (0, 90, 180, 270, im Uhrzeigersinn, nach dem
  Ausschnitt) in Video-Ebenen, siehe [`detheme.md`](../formats/detheme.md).
- **TURZX-Umwandlung:**
  - Die TURZX-App speichert Videos für quer gezeigte Themes hochkant. Display Engine liest die
    Videogröße aus der MP4-Datei und dreht das Video zurück (geprüft am ersten Bild von „APEX“
    gegen das Standbild im Theme).
  - Schriften, die nicht installiert sind, werden im Ordner `fonts` der Hersteller-App auf
    diesem PC gesucht und ins Theme gepackt. Mitgeliefert wird keine.
  - Einzelne Datums- und Zeitteile (Jahr, Monat, Tag, Stunde, Minute) als eigene Uhr-Formate.
  - Neuer Sensor `gpu.vram.load` (VRAM-Auslastung in %).
  - Neue Werte ohne Treiber: freier RAM (`mem.free`), Lautstärke (`audio.volume`),
    Laufwerkstemperatur (`drive.<n>.temp`) und die Namen von CPU, GPU und RAM als Text
    (`{cpu.name}` usw.).
  - Schnitte variabler Schriften wie „Bahnschrift SemiBold“ werden erkannt und gezeichnet.
  - Zahlen wie im Original: Die TURZX-Themes enthalten Beispielwerte („62°“, „4800M“,
    „888KB/s“). Danach richtet sich das Format; Netzgeschwindigkeit in ganzen KB/s.
  - Probe mit allen 28 Themes für 9,2": 382 übernommen, 102 angenähert, 28 verloren (vorher
    342, 68, 102). Verloren sind nur noch CPU-Lüfter und CPU-/GPU-Spannung.
- **Schneller:**
  - Das Videobild wird pro Ebene einmal in einem Durchgang gedreht und ohne Kopie gezeichnet.
  - JPEG nutzt die SIMD-Befehle der CPU.
  - Animierte Themes laufen mit bis zu 30 statt 20 Bildern/s.
  - Ein Bild von „APEX“ (Release-Build, ohne USB): Theme 17 ms, JPEG 12 ms. Vorher 320 ms nur
    für das Theme.
  - Auch der Entwickler-Build ist optimiert. Vorher brauchte er dort fast 1 s je Bild.
  - Alle Themes teilen sich einen Sensor-Hub. Öffnen plus erstes Bild dauert etwa 65 ms statt
    700 ms.
- **Flüssige Videos auf dem Display:**
  - Bilder knapp unter dem Takt (33 statt 33,3 ms) wurden halbiert; jetzt gilt 2 ms Spielraum.
  - JPEG-Kodierung läuft in einem eigenen Thread, während das vorige Bild über USB geht.
  - Feiner Windows-Zeitgeber (1 ms) nur, solange etwas animiert läuft.
  - Videos laufen im eigenen Takt (24 Bilder/s bleiben 24).
  - Gemessen am 9,2"-Display mit „APEX“: 24,2 Bilder/s (Video hat 24). Senden je Bild etwa
    19 ms (USB) plus 12 ms JPEG, jetzt überlappend. Vorher 15 Bilder/s.
  - `DE_FRAME_LOG=<datei>` schreibt alle 5 s Bildrate, Sende- und Wartezeiten je Display.
- **Grafikkarte:** Zeichnen kostet bei „APEX“ etwa 17 ms in einem eigenen Thread, Videos
  dekodiert auf Wunsch die GPU („Video-Framework: Hardware“). Die Grenze ist der USB-Versand
  (etwa 19 ms je Bild). Ein GPU-Renderer (DirectX/Vulkan) würde daran nichts ändern; deshalb
  gibt es keinen.
- **Neue Seite „Sensoren“ in den Einstellungen:**
  - CPU-Temperatur und -Leistung über den Treiber PawnIO (pawnio.eu), mit Zustand und Link.
    Der Treiber wird nicht mitgeliefert.
  - Spiel-FPS (`game.fps`) über Windows-Ereignisse, wie PresentMon.
  - Wetter von Open-Meteo: Ort automatisch über Windows oder per Ortssuche, oder aus.
  - Neue Sensoren und Texte siehe [`detheme.md`](../formats/detheme.md).
- **PawnIO gehört dazu:**
  - Der Installer legt das offizielle PawnIO-Setup (2.2.0) in den Programmordner und führt es
    still aus (`-install -silent`), wenn PawnIO fehlt oder älter als 2.0 ist. Klappt das
    nicht, läuft die Installation trotzdem weiter und zeigt einen Hinweis.
  - `tools/build-installer.ps1` lädt das Setup einmal von GitHub und nimmt es nur, wenn
    Größe, SHA-256 und Signatur stimmen.
  - In der App: „PawnIO installieren“ unter Einstellungen → Sensoren startet dasselbe Setup.
    Die Sensoren prüfen jede Minute neu; ein Neustart ist nicht nötig.
  - Wo Windows denselben Wert genauso genau liefert, bleibt Windows die Quelle: Der CPU-Takt
    kommt wie im Task-Manager aus denselben CPU-Zählern (APERF/MPERF), die PawnIO lesen würde.
    PawnIO liefert nur, was Windows nicht hat (Temperatur, Leistung).
- **Kein Konsolenfenster** mehr, auch nicht im Debug-Build.
- **Teilen:**
  - Der GitHub-Code lässt sich kopieren.
  - Alle Themes stehen unter **CC BY 4.0**: nutzen, ändern und weitergeben erlaubt, wenn der
    Urheber genannt wird. Es gibt keine Auswahl mehr, sondern eine kurze Erklärung mit Link.
  - Umgewandelte Themes tragen `meta.origin`. Beim Teilen fragt Display Engine nach dem
    ursprünglichen Urheber und der Erlaubnis. „Entdecken“ zeigt beides an
    (`ported_from`, `original_author`, siehe [`store.md`](../formats/store.md)).

### Farbwärme und Farbton im Testassistenten

- Neuer Schritt „Farben einstellen“ (zweiter Schritt): Das Display zeigt eine Farbtafel (Weiß,
  Grau, Rot, Orange, Gelb, Grün, Blau, Hautton, darunter Graustufen). Drei Regler wirken sofort:
  **Farbwärme**, **Farbton Rot** und **Sättigung**. Beim Abbrechen gilt wieder der Farbausgleich
  von vorher; die Werte stehen im Bericht.
- Farbwärme schwächt nur ab, nie verstärkt: wärmer = weniger Blau (und etwas Grün), kühler =
  weniger Rot. Weiß wird so nicht abgeschnitten.
- Farbton Rot verschiebt nur den Anteil, um den Rot die anderen Kanäle übersteigt: nach Blau
  (gegen „Rot wirkt orange“) oder nach Grün (gegen „Rot wirkt pink“). Grau und Weiß bleiben.
- Beide Regler auch im Dialog „Farbausgleich“.

### 9,2″: Hersteller-Themes gestaucht statt abgeschnitten (Test)

- Bisher wurden Themes in Hersteller-Größe (1920 × 480) 1:1 gezeigt; die 18 Pixel hinter dem
  Rahmen (im Querformat oben) fielen weg, alles saß etwas zu tief.
- Jetzt wie in TurzxOpenSource: Ausgabe 464 × 1920 (statt 462 sichtbar laut libre-panel), und
  Inhalte in Hersteller-Größe werden auf diese 464 gestaucht (480 → 464, nur in dieser Richtung).
  Nichts fällt mehr weg, Positionen verschieben sich anteilig wie beim Hersteller.
- Vorschaubilder der Bibliothek: kurze Seite jetzt mindestens 320 Pixel (vorher 90 bei breiten
  Themes), daher nicht mehr pixelig.

### CPU-Lüfter, CPU-Spannung, GPU-Spannung

- Die TURZX-App ist nicht quelloffen (TurzxOpenSource ist ein Nachbau ohne echte Messwerte).
  Quelle für Register und Formeln ist deshalb LibreHardwareMonitor (MPL-2.0).
- **CPU-Spannung** (`cpu.voltage`): SVI2-Telemetrie über PawnIO (`AMDFamily17`), AMD Zen bis
  Zen 3. Zen 4/5 und Intel liefern keinen Wert.
- **GPU-Spannung** (`gpu.voltage`): NvAPI `ClientVoltRailsGetStatus`, nur NVIDIA. Am Test-PC
  ausprobiert: 0,790 V im Leerlauf (RTX 5060 Ti).
- **Mainboard-Lüfter** (`board.fan.1` … `7`) und **CPU-Lüfter** (`cpu.fan` = Anschluss 2, wie
  bei ASUS üblich): PawnIO-Modul `LpcIO`, nur Nuvoton NCT6798D (z. B. ASUS ROG STRIX
  B550-F GAMING WIFI II).
- Neues Zahlenformat „Zahl mit 2 Nachkommastellen“ für Spannungen. Der Konverter übernimmt
  CPUFAN, CPUVOLTAGE und GPUVOLTAGE jetzt (angenähert, mit Hinweis).

## Ungeprüft

- Ob das Original über 999 KB/s auf MB/s umschaltet, ist nicht bekannt; alle Beispielwerte
  liegen darunter.
- Bei „HDDTEMP“ ist angenommen, dass die Nummer der Laufwerksnummer in Windows entspricht.
- **CPU-Temperatur und -Leistung:** PawnIO ist auf dem Test-PC nicht installiert. Geprüft
  sind nur die Formeln (Tests) und dass ohne Treiber nichts passiert.
- **Spiel-FPS:** ohne Adminrechte nicht ausprobiert. Welche DxgKrnl-Ereignisse Vulkan- und
  OpenGL-Spiele genau auslösen, ist nicht geprüft; dort kann der Wert abweichen.
- **Wetter:** Ortssuche und Abruf für Berlin ausprobiert. Der Windows-Standort war erreichbar.
  Die Koordinaten wurden beim Test nur lokal abgefragt, nicht ausgegeben und nicht gesendet.
- **Installer mit PawnIO:** nicht ausgeführt (braucht Adminrechte und richtet einen Treiber
  ein). Geprüft sind nur Versionsvergleich und Testumgebung.
- **Farbschritt:** Am Gerät reichte ±30 bei der Farbwärme nicht, daher jetzt ±60 (40–160).
  Ob das genügt, ist noch offen.
- **Stauchen auf 464:** am Gerät noch nicht angesehen. Ob die Hersteller-App genau so
  staucht, ist nicht belegt (sie ist nicht quelloffen); TurzxOpenSource gibt nur die Größen an.
- **CPU-Spannung und Lüfter:** brauchen Adminrechte; ohne sie nicht ausprobiert. Ob der
  CPU-Lüfter bei diesem Board wirklich an Anschluss 2 hängt, ist ungeprüft.

## Für später

- **Portable Version:** soll PawnIO ebenfalls voraussetzen. Beim ersten Start prüfen und das
  mitgelieferte Setup anbieten, wie in den Einstellungen.
