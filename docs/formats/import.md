# Fremde Themes: was der Konverter wie umrechnet

Diese Seite beschreibt, wie Display Engine fremde Theme-Formate in `.detheme` umwandelt
([detheme.md](detheme.md)) und was beim Export nach Turing passiert. Alles, was nicht 1:1 geht,
steht beim Umwandeln im Bericht.

Quellen für die Formate sind die öffentlich lesbaren Projekte TurzxOpenSource,
turing-smart-screen-python, libre-panel (`docs/THEMES.md`) und Bezel (Theme-Modell in
`bezel-core`). Code daraus wurde nicht übernommen. Die Zuordnung habe ich an deren
Beispieldateien geprüft (siehe [Phase 5](../phases/phase-5.md)).

## Schriften, die nicht installiert sind

Für jede Schrift, die auf diesem PC fehlt, sucht der Konverter der Reihe nach:

1. neben der Theme-Datei und in deren Unterordnern `font`/`fonts` (bei TURZX auch im
   `fonts`-Ordner der Hersteller-App, wenn das Theme darin liegt),
2. im Zwischenspeicher `%APPDATA%\Display Engine\font-cache\`,
3. im Internet bei Fontsource (`api.fontsource.org`, Dateien von `cdn.jsdelivr.net`). Dort gibt
   es nur frei lizenzierte Schriften (OFL, Apache u. a., darunter alle Google Fonts). Gesendet
   wird nur der Name der Schrift. Geladen werden normal und fett als TTF; die Lizenz steht in der
   Liste.

4. Gibt es sie dort nicht, schlägt er die Schriftseite auf dafont.com nach und zeigt die Lizenz,
   die dafont angibt (nur ein Hinweis). Herunterladen muss man selbst: `dl.dafont.com` verbietet
   in seiner robots.txt automatische Abrufe. „Auf dafont öffnen“ öffnet die Seite im Browser,
   die geladene ZIP nimmt „Datei wählen …“ direkt (Schriften werden ausgepackt).

Was gefunden wird, packt der Konverter ins Theme. Was nicht gefunden wird (z. B. DS-Digital, das
nicht frei ist), wird ersetzt. In der Liste „Schriften, die auf diesem PC nicht installiert sind“
kann man dann für jede Schrift eine Datei wählen, wie beim Hintergrundvideo.

## Sicherheit

- `.turtheme` und `.data` sind .NET-BinaryFormatter-Dateien (NRBF). Display Engine hat dafür
  einen eigenen Leser, der **nur Daten liest und nichts ausführt**.
  - Erlaubt sind nur Klassen aus dem Theme-Namensraum des Herstellers, `System.Drawing.*` und
    die Listen ``List`1``, ``Queue`1`` und ``ObservableCollection`1``. Jede andere Klasse bricht
    mit „unbekannte Klasse“ ab.
  - Grenzen: 64 MB Datei, 200 000 Objekte, 1024 Felder je Objekt, 48 Ebenen Tiefe, 1 MB je
    Text, 2 Mio. Feldelemente. Bilder höchstens 8192 × 8192.
- `theme.yaml` höchstens 1 MB, Schriften höchstens 32 MB. Bilder nur aus dem Theme-Ordner,
  Schriften nur aus dem Theme-Ordner oder `fonts/` von Turing. Pfade nach außen werden nicht
  gelesen und als „verloren“ gemeldet.

## TURZX `.turtheme`

| Quelle | Display Engine | Hinweis |
|---|---|---|
| Hintergrundbild | Bild-Ebene, ganze Leinwand | |
| Bild-Elemente | Bild-Ebene | |
| Text | Text-Ebene | Schriftgröße pt × 96/72 |
| Sensorwert | Sensorwert-Ebene | Einheit über `ShowUnit`, wie beim Hersteller als Buchstabe dahinter |
| Balken | Balken-Ebene | |
| Bogen (`ArchBar`) | Ring | Breite auf ungerade gerundet, Start = `startPer` × 3,6° |
| Farbverlauf im Text (`GrDirection` 1–4, `GrColor`) | `gradient`, `gradient_dir` = `GrDirection` − 1 | Verlauf von `color` nach `GrColor` über den Textkasten, den GDI+ misst (Arten wie `LinearGradientMode`). Diagonal am ROG-Vorschaubild nachgemessen, senkrecht und waagerecht an zwei weiteren Themes angesehen, diagonal rückwärts abgeleitet |
| Zeiger mit Bild (`Clock`) | Bild mit `rotate_from` | Bild um den Drehpunkt `centerX/centerY` in eine durchsichtige Fläche gesetzt (Drehpunkt = Mitte); `angle` = Winkel beim kleinsten Wert (0 = oben), `endAngle` = Umfang. Abgelesen an zwei Beispielen, nicht dokumentiert. Uhrzeiger (`TIME`) noch nicht |
| Farben | `#RRGGBBAA` | ARGB, benannte .NET-Farben (Tabelle der 140 Webfarben), Systemfarben → Grau |
| Pfadanimationen, `DataQueue`, `themePic` | – | verloren, mit Hinweis |
| CPU-Temperatur, -Leistung | `cpu.temp`, `cpu.power` | angenähert: braucht den Treiber PawnIO |
| Spiel-FPS (`FPS`) | `game.fps` | angenähert: Programm im Vordergrund, Adminrechte |
| Wetter (`Weather`) | Text `{weather.text}` | angenähert: Open-Meteo, eigene Wortwahl |
| Gehäuselüfter, Pumpe (`CASEFAN1–3`, `WATERPUMP`) | `board.fan.1/3/4/6` | angenähert: Anschluss angenommen (ASUS, NCT6798D), PawnIO |
| `APM` | `input.apm` | angenähert: als Tasten und Mausklicks pro Minute gedeutet |

**Text:** Die Hersteller-App zeichnet Text mit GDI+ `DrawString` an `(posX, posY)`. Der
Konverter setzt bei Text-Ebenen `gdi: true`; unter Windows zeichnet Display Engine sie dann
selbst mit GDI+ (gleiche Schrift, Größe in Pixeln = pt × 96/72, Kantenglättung wie dort). Ohne
GDI+ gilt eine Näherung: 1/6 Em Innenabstand, Grundlinie eine Windows-Oberlänge (OS/2
`usWinAscent`) unter `posY`.

**Hintergrundvideo:** Die Hersteller-App schneidet beim Umwandeln einen Ausschnitt aus dem Video
(`crop.rect` in Pixeln des Quellvideos `SWith` × `SHeight`; bei `potritMode` im um 90° im
Uhrzeigersinn gedrehten Video) und vergrößert ihn auf die Displaygröße. Der Konverter übernimmt
das als `crop` der Video-Ebene.

Geprüft mit einer echten `.turtheme` (9,2″, „Call of the Night“):
- Text: im Vorschaubild der Datei (`themePic`, von der Hersteller-App gezeichnet) und in der
  Vorschau von Display Engine liegen alle Textkanten auf denselben Pixeln.
- Video: Der Ausschnitt (0, 0, 1656 × 414 von 1920 × 480) passt am besten zum Video, das die
  Hersteller-App daraus erzeugt hat (verglichen mit dessen erstem Bild; versetzte Ausschnitte
  passen schlechter). Andere Elementarten (Balken, Ringe, Diagramme) sind mit
echten Dateien noch **ungeprüft**.

## TURZX `.data` (alte 3,5″-Themes)

- 72 dpi, also pt = px. Schrift Arial Bold.
- Bögen: x + 30 − offsetX, Seitenlänge `archR`, Breite `archWidth`, Start `startPer` × 3,6° + 90°.
- Balken ohne Höhe bekommen 13 px. Der CPU-Takt-Balken geht bis 8000 MHz.
- Eigene Elemente mit festem Text (`valueStr`) werden zu Text-Ebenen.

## turing-smart-screen-python `theme.yaml`

- Größe aus `display.DISPLAY_SIZE` und `DISPLAY_ORIENTATION`.
- Ohne Angabe gilt: `ANCHOR: lt`, `SHOW: False`, `CLOCKWISE: False`.
- Text ohne `BACKGROUND_IMAGE` hat bei Turing einen Farbkasten (`BACKGROUND_COLOR`, sonst weiß).
  Display Engine zeichnet ihn als Fläche mit geschätzter Breite (Zeichen × 0,62 Schriftgröße):
  **angenähert**.
- `RADIAL`: Rahmen = Mitte ± `RADIUS`, der Ring reicht von `RADIUS − WIDTH` bis `RADIUS`.
  Startwinkel = Turing-Winkel + 90°.
- `GPU.MEMORY` (alt): als Text ist das belegter VRAM. Als Balken oder Ring meint Turing Prozent;
  das geht verloren.
- Schriften aus `../../fonts/<FONT>` werden ins Theme eingebettet, wenn sie da sind.
- Wetter als Text: `TEMPERATURE`, `TEMPERATURE_FELT`, `HUMIDITY` werden zu `weather.temp`,
  `weather.feels`, `weather.humidity`, `WEATHER_DESCRIPTION` zu `{weather.condition}`
  (**angenähert**: Wetter von Display Engine statt OpenWeatherMap). `UPDATE_TIME` geht verloren.
- Ping, eigene Python-Sensoren und RGB-Licht: verloren.
- Turing füllt Zahlen links mit Leerzeichen auf (`MIN_SIZE`, sonst die Vorgabe aus `stats.py`, z. B.
  5 bei Laufwerken). Bei Schrift mit fester Breite steht das Textende damit fest; Display Engine
  setzt solchen Text deshalb rechtsbündig bis dorthin.
- Zahlen erscheinen im Format von Display Engine (deutsches Komma, Leerzeichen vor `%`).

## libre-panel `theme.json`

Erkannt an `"format": "libre-panel-theme/…"`. Geöffnet wird die `theme.json` selbst oder ihr
Ordner.

- Größe aus `display.width`/`height` (dort schon gedreht). Farben `#rgb`, `#rrggbb`,
  `#rrggbbaa` und `@name` aus der `palette`.
- Text, Uhr und Messwert: `x` ist je nach `align` linker Rand, Mitte oder rechter Rand, `y` die
  Oberkante der Zeile, `font_size` in Pixeln.
- Uhr: strftime-Muster werden auf die festen Muster von Display Engine abgebildet
  (`%H:%M` → Uhrzeit, mit `%S` → mit Sekunden, `%A` → Wochentag, Datumsmuster → Datum lang
  oder kurz). Alles außer `%H:%M`, `%H:%M:%S`, `%A` und rein numerischen Daten ist
  **angenähert**.
- Messwert: `{value…}{unit}` bzw. `:bytes` → Wert mit Einheit, sonst nur die Zahl. Text vor und
  nach der Klammer wird Präfix und Suffix.
- `gauge` → Ring. libre-panel zählt Grad im Uhrzeigersinn ab 3 Uhr, Display Engine ab 12 Uhr:
  Start = Start + 90°, Umfang = Ende − Start. Dicke in Pixeln.
- `bar` → Balken (`up`/`down` senkrecht), `graph` → Verlauf (`history` = Punkte), `rect` →
  Fläche, `image` → Bild (nur aus dem Theme-Ordner).
- Messwerte:

  | libre-panel | Display Engine |
  |---|---|
  | `cpu.load`, `cpu.core.N.load`, `gpu.load`, `gpu.temp`, `gpu.power`, `mem.load`, `mem.used`, `mem.total`, `net.up`, `net.down` | gleich |
  | `cpu.freq`, `gpu.freq` | `cpu.clock`, `gpu.clock` |
  | `gpu.fan` (U/min), `gpu.fan.percent` | `gpu.fan.rpm`, `gpu.fan` |
  | `gpu.mem.used`, `gpu.mem.total` | `gpu.vram.used`, `gpu.vram.total` |
  | `sys.uptime` | `uptime` |
  | `disk.load`/`used`/`total` | `disk.C.…` (**angenähert**: Laufwerk C:) |
  | `cpu.temp`, Medien, Namen, Lüfter, Spiele-Berichte u. a. | verloren |

- Schalter (`switches`) gelten mit ihrem Startwert: Was nur bei ausgeschaltetem Schalter sichtbar
  wäre, fehlt. Bedingungen auf Messwerte (`needs`) entfallen, das Element ist immer sichtbar
  (**angenähert**).
- Verloren: `module`, `icon`, `fan`, `list`, `calendar`, `weather`, `analog`, `symbol`, `earth`
  und weitere Sonderelemente, ausgeblendete Elemente.
- Angenähert: Drehung, Leuchten, Schatten, Oberflächeneffekte, Umrandungen, Verläufe (eine
  Farbe), Großschreibung, automatischer Wertebereich, Hintergrund-Verlauf und Lichtfeld.
  Animationen gibt es nicht; Werte springen.
- Die Schriften von libre-panel (Barlow, JetBrains Mono u. a.) liegen nicht im Theme. Sind sie
  auf dem PC installiert, werden sie benutzt, sonst Segoe UI (**angenähert**).

Geprüft an den 138 Beispiel-Themes von libre-panel: alle 138 lassen sich lesen.

## Bezel `.bezeltheme` und `theme.json`

Ein `.bezeltheme` ist ein Zip mit `theme.json` und `assets/…`. Erkannt wird `theme.json` an
`schema`, `canvas` und `elements`.

- Rahmen (`frame`) in Pixeln. Text steht bei Display Engine senkrecht mittig: Für `valign`
  oben oder unten wird ein Streifen von 1,25 × Schriftgröße an den Rand gelegt.
- `shape` → Fläche (Ellipse als abgerundetes Rechteck, nur bei Kreisen genau), `text` →
  Text, Uhr oder Messwert, `bar` → Balken, `ring` → Ring (Winkel wie bei Display Engine ab
  12 Uhr; gegen den Uhrzeigersinn wird **angenähert**), `graph` → Verlauf, `image` → Bild.
- Verläufe: die erste Farbe. Hintergrund-Video: nur das Standbild, sonst nichts.
- Messwerte: `cpu.usage` → `cpu.load`, `cpu.frequency` → `cpu.clock`, `gpu.usage` →
  `gpu.load`, `gpu.temperature` → `gpu.temp`, `memory.percent`/`used`/`total` → `mem.…`,
  `system.uptime` → `uptime`, `net.up`/`down` und `gpu.power` gleich. Verloren:
  `cpu.temperature`, Hostname, Laufwerksdurchsatz.
- Verloren: Zeiger (`needle`).

Geprüft an den 6 Beispiel-Themes von Bezel: alle 6 lassen sich lesen.

### Sicherheit beim Zip

- Höchstens 512 Dateien, je Datei 32 MB, insgesamt 96 MB entpackt, `theme.json` höchstens
  4 MB. Es wird nie mehr gelesen als erlaubt, egal was im Zip-Kopf steht.
- Namen mit `..`, Laufwerksbuchstaben oder führendem `/` werden übersprungen. Entpackt wird nur
  in den Speicher, nichts auf die Platte.

## Export nach TURZX (`.turtheme`)

Ziel ist die TURZX-App 4.2.1.3. Klassen- und Feldnamen mit Typen stammen aus echten Themes
dieser App-Version (ausgelesen, nicht geraten); eine exportierte Datei hat dieselben 15 Klassen
mit denselben Feldern. **In der TURZX-App selbst ist der Export ungeprüft.**

- Nur für Leinwände, die es bei TURZX gibt: 1920 × 480, 480 × 1920 (hochkant) und 960 × 320.
- Feste Teile (Hintergrund, Bilder, feste Texte, Flächen) werden zu Bildern gerendert. Jede
  zusammenhängende Gruppe wird ein eigenes, zugeschnittenes Bild, damit die Reihenfolge der
  Ebenen bleibt.
- Sensorwerte, Uhrzeit/Datum, Balken und Ringe werden TURZX-Elemente (Namen und Einheiten wie in
  echten Themes, z. B. `CPULOAD` mit `%`). Messwerte, die TURZX nicht hat, gehen verloren.
- Videos erscheinen als Standbild, Verläufe gehen verloren, Effekte fallen weg (Bericht).
- Schriften aus dem Theme kennt TURZX nicht; dann steht Arial drin.

## Export nach Turing

`de theme export-turing` und der Konverter-Reiter schreiben einen Ordner:

- `theme.yaml`. Die Größe ist die Turing-Größe mit dem ähnlichsten Seitenverhältnis
  (1920 × 462 → 8,8″ quer, 1920 × 480).
- `background.png` enthält alle festen Ebenen (Flächen, Bilder, Texte), die Hintergründe der
  Balken und die Spuren der Ringe. Liegt ein fester Text über einem Wert, liegt er danach
  darunter; das meldet der Bericht.
- `preview.png`.
- Jeder Turing-Wert kann nur einmal vorkommen. Weitere Ebenen mit demselben Wert und Werte, die
  Turing nicht kennt (z. B. Verläufe), sind verloren.
- Schriften aus dem Theme werden mitkopiert, sonst nimmt der Export Roboto von Turing.
- Im Turing-Programm selbst ist der Export **noch ungeprüft**.

## Export nach libre-panel und Bezel

Beide Formate kennen dieselben Grundbausteine wie Display Engine. Deshalb bleibt jede Ebene
einzeln erhalten, nichts wird zu einem Bild gerendert. Feldnamen laut `docs/THEMES.md` von
libre-panel und `crates/bezel-themes/src/dto.rs` von Bezel. Mit den Programmen selbst ist das
Ergebnis **ungeprüft**. Geprüft ist nur, dass der eigene Import die Dateien wieder genauso liest
(Tests `libre_panel_export_reads_back`, `bezel_export_reads_back`).

- **libre-panel:** Ordner `<Name> (libre-panel)` mit `theme.json` (`"format":
  "libre-panel-theme/1"`, `display.model: "custom"`) und `assets/`. Text: `x` je nach `align`,
  `y` = Oberkante der Zeile. Schriften aus Windows werden zu Barlow (`builtin:`), eingebettete
  Schriften werden mitkopiert. Ringe: Winkel ab 3 Uhr (Start − 90°).
- **Bezel:** `.bezeltheme` (Zip mit `theme.json` und `assets/`), `schema: 1`, Farben
  `#rrggbbaa`. Text bekommt den ganzen Rahmen mit `valign: "middle"`. Ringe: Winkel wie bei
  Display Engine. Drehung geht verloren.
- Bei beiden: Laufwerk C: wird zum System- bzw. Hauptlaufwerk (angenähert), Videos werden zum
  Standbild, Animationen und Ton gehen verloren, eigene Eigenschaften gelten mit ihrem Wert.
- TURZX `.data` (alte 3,5″-Themes) wird nicht geschrieben: Dafür gibt es keine geprüfte
  Vorlage aller Felder, die die alte App erwartet.
