# Theme-Format `.detheme` (Version 1)

Ein `.detheme` ist eine ZIP-Datei mit:

| Datei | Pflicht | Inhalt |
|---|---|---|
| `theme.json` | ja | Aufbau des Themes, siehe [Schema](detheme-1.schema.json) |
| `assets/<name>` | nein | Bilder (PNG, JPEG) und Schriften (TTF, OTF), keine Unterordner |
| `preview.png` | nein | Vorschaubild in voller Theme-Größe (lange Seite höchstens 1920 Pixel). Bibliothek und „Entdecken“ zeigen es, ohne das Theme zu laden; ältere, kleinere Vorschaubilder werden ignoriert und das Theme wird gerendert. |
| `preview.gif` | nein | kurze Vorschau-Animation, nur in Dateien, die Display Engine zum Teilen hochlädt. Beim Laden wird sie übergangen; der Server legt sie getrennt ab. |

Am einfachsten baust du ein Theme im **Editor** von Display Engine (Reiter „Editor“). Zum Bauen
von Hand geht auch ein Ordner mit denselben Dateien. `de theme pack <ordner> <datei.detheme>`
packt ihn, `de theme check <datei>` prüft ihn, `de theme render <datei> --out bild.png` zeichnet
ihn einmal mit den echten Werten des PCs.

## Regeln

- **Reine Daten.** Es gibt keine Skripte, keine Ausdrücke und keine Pfade außerhalb des Themes.
  Unbekannte Felder sind ein Fehler.
- **Grenzen:** höchstens 256 Dateien, 32 MB je Datei, 96 MB zusammen, 256 Ebenen, Leinwand
  16–4096 Pixel je Seite. Bilder werden höchstens bis 4096 Pixel je Seite dekodiert.
- **Andere Dateien im ZIP** (z. B. von Packprogrammen) werden ignoriert und nie entpackt.
- **Positionen** (`rect`) sind Anteile der Leinwand von 0 bis 1. Schriftgrößen, Radien und
  Ringdicken sind Anteile der Leinwandhöhe. So passt ein Theme auch auf andere Auflösungen.
- **Farben** als `#rrggbb` oder `#rrggbbaa`.
- **Schriften:** eine in Windows installierte Familie (`Segoe UI`) oder eine Datei im Theme
  (`assets/meine.ttf`). Fehlt die Familie, nimmt Display Engine Segoe UI.

## Ebenen

| `type` | Zeigt | Wichtige Felder |
|---|---|---|
| `rect` | Fläche | `color`, `radius` |
| `image` | Bild aus `assets/` | `src`, `cover` (füllen statt ganz zeigen) |
| `video` | Video aus `assets/` (MP4, M4V, MOV, WMV, AVI, MKV), läuft in Schleife | `src`, `cover`, `poster` (Standbild aus `assets/`, solange das Video nicht läuft), `crop` (Ausschnitt des Videos als Anteile `x`, `y`, `w`, `h`; gilt nicht für `poster`), `rotate` (0, 90, 180 oder 270: Videobild nach `crop` im Uhrzeigersinn drehen, z. B. für hochkant gespeicherte Videos) |
| `text` | fester Text; `{cpu.name}`, `{gpu.name}`, `{mem.name}` werden durch Namen dieses PCs ersetzt (z. B. „Ryzen 7 5700X3D“, „RTX 3080 Ti“, „32G“), `{weather.text}` („Teilweise bewölkt 20° Nordostwind“), `{weather.condition}` und `{weather.place}` durch das aktuelle Wetter | `text`, `style` |
| `sensor` | Sensorwert als Text | `sensor`, `format` (`value_unit`, `value` oder eine Zahl ohne Einheit: `mb`, `gb`, `ghz`, `kb_s`, `mb_s`, `gb0` = ganze GB), `prefix`, `suffix`, `style` |
| `bar` | Balken | `sensor`, `min`, `max`, `color`, `background`, `radius`, `vertical` |
| `ring` | Kreisbogen | `sensor`, `min`, `max`, `color`, `background`, `thickness`, `start`, `sweep` |
| `graph` | Verlauf | `sensor`, `min`, `max`, `color`, `points` |
| `clock` | Uhrzeit/Datum | `format`: `time`, `time_seconds`, `date_long`, `date_short`, `date_iso`, `weekday`, `weekday_short`, `weekday_short_en`, `year`, `month`, `day`, `hour`, `hour12`, `minute`, `second` (die letzten sechs zweistellig; `hour12` im 12-Stunden-Takt) |

`style`: `font`, `bold`, `size`, `color`, `align` (`left`, `center`, `right`), `gdi` (optional, `true`: wie Windows GDI+ `DrawString` setzen, für Themes aus der TURZX-App; das Rechteck hängt dann links/mittig/rechts und oben am GDI+-Zeilenkasten, und der Text wird nicht verkleinert; Schriften aus dem Theme werden dafür direkt aus der Datei geladen), `gradient` (optional, zweite Farbe: Verlauf von `color` dorthin über den Textkasten) und `gradient_dir` (`0` waagerecht, `1` senkrecht, `2` diagonal von links oben, `3` diagonal von rechts oben). Zu langer Text
wird kleiner gezeichnet, damit er in `rect` passt.

## Für welches Display (`meta.display`)

Optional: Kennung aus dem Gerätekatalog, z. B. `turzx-9.2-usb`. Im Editor heißt das Feld
„Gemacht für“; die Leinwand bekommt dann die volle Größe des Bildspeichers (beim 9,2″
1920 × 480, davon sind 462 Zeilen sichtbar). Ein Theme, das für das gewählte Display gemacht
ist oder genau dessen Bildspeichergröße hat, gilt in der Bibliothek als passend und wird 1:1
gezeigt; der verdeckte Rand fällt weg.

## Eigene Version eines Themes (`meta.fork_of`)

Optional. Ein „Fork“ ist eine eigene Version eines anderen Themes, angelegt mit **Forken** in
der Bibliothek oder in „Entdecken“. `fork_of` nennt das Vorbild: `id` (Kennung in „Entdecken“,
leer, wenn das Vorbild nicht geteilt war), `name` und `author`. Wird der Fork geteilt, prüft
der Server die Kennung und „Entdecken“ zeigt „Fork von …“ mit dem Original.

## Effekte und Animation (`fx`)

Jede Ebene kann ein Objekt `fx` haben. Alle Felder sind optional; fehlt `fx`, gilt der Standard.

| Feld | Standard | Bedeutung |
|---|---|---|
| `name` | leer | Name in der Ebenenliste des Editors |
| `hidden` | `false` | Ebene nicht zeichnen |
| `opacity` | `1` | Deckkraft 0–1 |
| `rotate` | `0` | Drehung in Grad um die Mitte der Ebene (−360 bis 360) |
| `anim` | `none` | `pulse`, `blink`, `spin`, `scroll_left`, `scroll_right`, `scroll_up`, `scroll_down`, `shake`, `float`, `breathe` |
| `period` | `2` | Dauer eines Durchlaufs in Sekunden (0,1–600) |
| `amount` | `0.5` | Stärke 0–1 (nicht bei `spin` und `scroll_*`) |
| `show_if` | – | nur zeigen, wenn diese Ja/Nein-Eigenschaft an ist |
| `color_from` | – | Farbe aus dieser Farb-Eigenschaft |
| `text_from` | – | Text aus dieser Text-Eigenschaft (nur `text`) |
| `opacity_from` | – | Deckkraft zusätzlich aus dieser Regler-Eigenschaft (Anteil zwischen `min` und `max`) |
| `segments` | `0` | `bar`, `ring`: in so viele Abschnitte mit Lücken teilen (0 = durchgehend) |
| `reverse` | `false` | `bar`: füllt von rechts bzw. von oben |
| `square` | `false` | `ring`: gerade statt runde Enden |
| `fill` | – | `graph`: Farbe der Fläche unter der Linie (sonst Linienfarbe, durchscheinend) |
| `border`, `border_width` | –, `0` | `graph`: Rahmen in dieser Farbe und Breite (Anteil der Leinwandhöhe) |
| `line_width` | `0` | `graph`: Linienbreite als Anteil der Leinwandhöhe (0 = Standard) |
| `rotate_from` | – | Zeiger: Sensor, der die Ebene zusätzlich um ihre Mitte dreht (z. B. Tachonadel als Bild, Drehpunkt in der Bildmitte) |
| `rotate_min` / `rotate_max` | `0` / `100` | Zeiger: Wertebereich; `rotate_min` dreht um 0°, `rotate_max` um `rotate_sweep` |
| `rotate_sweep` | `0` | Zeiger: Grad im Uhrzeigersinn über den ganzen Bereich (−720 bis 720); Startwinkel ist `rotate` |

Hat eine Ebene eine Animation, zeichnet Display Engine das Theme 20-mal pro Sekunde neu. Die
Sensoren werden trotzdem nur im Takt von `canvas.refresh_ms` gelesen.

## Eigene Eigenschaften (`properties`)

Werte, die man später in der Bibliothek rechts unter „Eigenschaften“ einstellt, ohne das Theme
zu ändern. Die Werte speichert die Bibliothek je Eintrag; das Theme bleibt unverändert.

```json
"properties": [
  { "id": "akzent", "label": "Akzentfarbe", "type": "color", "value": "#5865f2" },
  { "id": "uhr", "label": "Uhr zeigen", "type": "toggle", "value": true },
  { "id": "hell", "label": "Helligkeit Rahmen", "type": "slider", "min": 0, "max": 100, "value": 80 },
  { "id": "gruss", "label": "Begrüßung", "type": "text", "value": "Hallo" }
]
```

- `id`: a–z, A–Z, 0–9, `_` und `-`, höchstens 32 Zeichen, eindeutig. Höchstens 32 Eigenschaften.
- `label`: höchstens 48 Zeichen. Text-Werte höchstens 200 Zeichen.
- Verknüpfungen (`show_if` usw.) müssen auf eine Eigenschaft der passenden Art zeigen, sonst ist
  das Theme ungültig.

## Ton (`audio`)

```json
"audio": { "src": "assets/regen.mp3", "volume": 0.8 }
```

- `src`: Datei im Paket unter `assets/` (MP3, WAV, M4A, AAC, WMA, FLAC oder OGG).
- `volume`: 0 bis 1, Standard 1. Zusätzlich gelten Lautstärke und Stumm aus den Einstellungen.
- Der Ton läuft in Schleife über die Lautsprecher des PCs, solange das Theme auf einem Display
  gezeigt wird (nicht in der Vorschau im Programm).

## Sensoren


| Name | Einheit | Quelle |
|---|---|---|
| `cpu.load`, `cpu.core.<n>.load` | % | Leistungsindikatoren (wie Task-Manager) |
| `cpu.clock` | MHz | Leistungsindikatoren |
| `cpu.temp`, `cpu.power` | °C, W | Treiber PawnIO (muss installiert sein, Adminrechte), siehe unten |
| `cpu.fan`, `cpu.fan.percent`, `board.fan.<n>` | U/min, % | Mainboard-Chip Nuvoton NCT6798D über PawnIO; CPU-Lüfter = Anschluss 2 (ASUS), % = Ansteuerung |
| `game.fps` | Bilder/s | Programm im Vordergrund, Windows-Ereignisse (ETW), Adminrechte |
| `input.apm` | pro Minute | gedrückte Tasten und Maustasten der letzten 60 s; gezählt wird nur die Anzahl |
| `weather.temp`, `weather.feels`, `weather.humidity`, `weather.wind` | °C, °C, %, km/h | Open-Meteo, siehe unten |
| `mem.load`, `mem.used`, `mem.total`, `mem.free` | %, Bytes | Windows |
| `audio.volume` | % | Lautstärke des Standard-Lautsprechers (0 bei Stumm), Core Audio |
| `drive.<n>.temp` | °C | Temperatur des physischen Laufwerks n (`\.\PhysicalDrive<n>`), ohne Treiber |
| `uptime` | Sekunden | Windows |
| `net.down`, `net.up` | Bytes/s | Leistungsindikatoren, alle Netzwerkkarten |
| `disk.<Laufwerk>.load/used/free/total` | %, Bytes | Windows, nur feste Laufwerke |
| `gpu.load`, `gpu.vram.used` | %, Bytes | Leistungsindikatoren der Haupt-GPU |
| `gpu.vram.total` | Bytes | DXGI |
| `gpu.vram.load` | % | belegt / gesamt (aus den beiden Werten darüber) |
| `gpu.temp`, `gpu.clock`, `gpu.fan.rpm` | °C, MHz, U/min | D3DKMT (Windows, alle Hersteller) |
| `gpu.fan`, `gpu.power` | %, W | nur NVIDIA, über NVML aus dem Treiber |

Haupt-GPU ist die mit dem meisten eigenen VRAM. Werte, die es auf einem PC nicht gibt, zeigt
ein Theme als „–“.

**CPU-Temperatur und -Leistung** liest Display Engine über den Treiber
[PawnIO](https://pawnio.eu). Der Treiber wird nicht mitgeliefert. Eingebettet sind nur zwei
unveränderte, signierte Module aus dem offiziellen Release (`AMDFamily17`, `IntelMSR`, LGPL-2.1,
siehe `crates/de-sensors/pawnio/README.md`). Aufgerufen werden nur deren Lesefunktionen:
- AMD Zen (Familie 17h–1Ah): Temperatur aus SMN `0x59800` (Tctl, bei alten Ryzen mit dem
  bekannten Abzug), Leistung aus dem Paket-Energiezähler (MSR `0xC001029B`).
- Intel: TjMax (MSR `0x1A2`) minus Paket-Abstand (`0x1B1`), Leistung aus `0x611`.

**Spiel-FPS** (`game.fps`): gezählt werden die Present-Ereignisse von DXGI und Direct3D 9;
für Programme ohne diese (Vulkan, OpenGL) die Blit-/Flip-Ereignisse von DxgKrnl. Die
Ereignis-Sitzung läuft nur, solange ein Theme den Wert zeigt, und endet 30 s danach.

**Wetter**: von Open-Meteo (Daten CC BY 4.0), nur solange ein Theme Wetter zeigt, höchstens
alle 15 Minuten. Der Ort kommt von Windows (Einstellung „Automatisch“) oder aus der Ortssuche
in den Einstellungen unter „Sensoren“.
