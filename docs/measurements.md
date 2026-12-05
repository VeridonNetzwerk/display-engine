# Messungen

Gemessen mit `de bench` (Release-Build). RAM = private Bytes des Prozesses,
CPU = Anteil am ganzen PC (CPU-Zeit / Wandzeit / logische Kerne).
Referenz-PC: AMD Ryzen 7 5700X3D (8 Kerne / 16 Threads), 48 GB, Windows 11.

## Phase 0 – 2026-11-28

| Szenario | Ziel (Entwurf §5) | Gemessen | Ergebnis |
|---|---|---|---|
| 1 Display (virtuell, 9,2"), Bild, 1 Bild/s, 60 s nach 10 s Aufwärmen | ≤ 35 MB, ≤ 0,2 % | Ø 8,6 MB (max 8,7 MB), Ø 0,182 % (2,92 % eines Kerns) | erfüllt |

Anmerkungen:
- Der Bench rendert **jeden Takt komplett neu** (schlechtester Fall). Die Engine wird ein
  unverändertes Bild später gar nicht neu rendern; dann sinkt die CPU-Last gegen null.
- Kein USB-Versand enthalten (virtuelles Display). Kodierung (PNG/JPEG) und USB kommen in
  Phase 1 dazu und werden dort gemessen.
- Ein Fenster ist nicht enthalten. Das Phase-0-Fenster (minifb) belegte im Task-Manager
  rund 33 MB Arbeitssatz.

Befehl:

```powershell
target\release\display-engine.exe bench testbild.png --virtual turzx-9.2-usb --seconds 60 --warmup 10 --fps 1
```

## Phase 1 – mit Kodierung wie beim Senden

Gemessen am 2026-11-28 mit `--encode` (PNG, bei mehr als 950 000 Byte JPEG-Ersatz), Release-Build,
1 Bild/s, 40 s nach 5 s Aufwärmen, 9,2" virtuell. Jedes Bild wird neu gerendert **und** neu kodiert.

| Bild | Ziel | Ergebnis |
|---|---|---|
| Testbild (Flächen, PNG passt) | ≤ 35 MB, ≤ 0,2 % | Ø 9,7 MB (max 9,8), Ø 0,178 % |
| Rauschen 1920×480 (PNG zu groß → JPEG) | ≤ 35 MB, ≤ 0,2 % | Ø 9,4 MB (max 9,8), Ø 0,286 % |
| Testbild ohne `--encode` (Vergleich) | – | Ø 8,9 MB, Ø 0,188 % |

Anmerkungen:
- Rauschen ist der ungünstigste Fall und liegt im Dauertakt über 0,2 %. Ein festes Bild
  wird aber nur **einmal** gesendet; danach rechnet Display Engine nichts mehr. Für ein
  stehendes Bild ist das Ziel damit erfüllt. Für Sensor-Themes (Phase 4) wird nur bei Änderung
  neu gerendert.
- USB-Übertragung selbst ist noch nicht gemessen; das geht nur am echten Gerät.

## Phase 2 – Fenster und Infobereich

Gemessen am 2026-11-28 mit `tools/measure-ui.ps1` (Release, ohne Admin-Manifest gebaut mit
`DE_AS_INVOKER=1`, `--virtual-only`, 6 Bilder in der Bibliothek, letztes Bild wiederhergestellt).
Je 30 s; nach dem Schließen 12 s Wartezeit.

| Zustand | Ziel | OpenGL (verworfen) | Software-Zeichnung |
|---|---|---|---|
| Fenster offen, Leerlauf | ≤ 150 MB, ≤ 0,5 % | 134,5 MB, 0,00 % | **21,0 MB**, 0,00 % |
| Nur Infobereich | ≤ 20 MB, ≤ 0,05 % | 94,1 MB | **12,1 MB**, 0,00 % |

Der Grafiktreiber bleibt nach dem Schließen geladen; darum zeichnet das Fenster in Software.
Beim Schließen werden außerdem Vorschau und Kachelbilder freigegeben.

## Phase 3 – GIF, Video, Diashow

Gemessen am 2026-11-29 mit `tools/measure-ui.ps1` (Release, `DE_AS_INVOKER=1`, `--virtual-only`),
je 20 s. Der Inhalt läuft dabei auf dem virtuellen Display (ohne JPEG und USB). Testvideos selbst
erzeugt (Farbflächen, H.264, 30 Bilder/s).

| Inhalt | Fenster offen | Nur Infobereich |
|---|---|---|
| GIF 960×240, 16 Bilder/s | 35,9 MB, 0,90 % | 27,1 MB, 0,92 % |
| Diashow (8 s je Bild) | 35,0 MB, 0,01 % | 25,4 MB, 0,01 % |
| Video 1280×720 | 125,8 MB, 3,18 % | 117,0 MB, 3,60 % |
| Video 1920×1080 | 228,4 MB, 4,44 % | 217,7 MB, 5,07 % |

Zeit je Bild (`cargo run --release -p de-ui --example anim_timing`, 9,2" quer):

| Quelle | Dekodieren | Einpassen | JPEG | App-Weg (parallel) |
|---|---|---|---|---|
| GIF 960×240 | 1,2 ms | 6,1 ms | 12,8 ms | 75 Bilder/s |
| Video 720p | 6,2 ms | 6,4 ms | 12,5 ms | 73 Bilder/s |
| Video 1080p | 14,3 ms | 2,3 ms | 13,3 ms | 60 Bilder/s |

Vor den Verbesserungen (Einpassen über tiny-skia, alles nacheinander) schaffte 1080p 19 Bilder/s
und das GIF kostete 2,0 % CPU.

Speicher beim reinen Dekodieren (Windows-H.264-Decoder): 240p 22 MB, 480p 51 MB, 720p 93 MB,
1080p 191 MB. Andere Ausgabeformate (NV12 statt RGB32) und weniger Decoder-Threads änderten
nichts; die Thread-Zahl nimmt der Decoder nach dem Einrichten nicht mehr an
(`E_INVALIDARG`). 1080p liegt damit über dem Ziel von 150 MB.

### Phase 3 Teil 2 – Webseite und Fenster

Gemessen am 2026-11-29, Release, `--virtual-only`, Fenster offen, 20 s, 5 Bilder/s. Gezählt sind
display-engine.exe und die WebView2-Prozesse mit dem Datenordner von Display Engine.

| Inhalt | display-engine.exe | mit WebView2 | CPU gesamt |
|---|---|---|---|
| Eigene HTML-Uhr | 25,5 MB | 215,7 MB | 3,13 % |
| Fenster (Editor) | 35,8 MB | – | 0,29 % |

Nach dem Wechsel auf ein Standbild: 0 WebView2-Prozesse, 25 MB.

Mit Browser-Helfer ohne Adminrechte (erzwungen mit `DISPLAY_ENGINE_WEB_HELPER=1`): Hauptprogramm
26 MB, Helfer 5 MB, zusammen mit WebView2 220,7 MB, CPU 3,24 %.

## Phase 4 – Sensoren und Themes

Gemessen am 2026-11-29 mit `tools/measure-ui.ps1` (Release, `--virtual-only`), je 20 s,
Beispiel-Theme „Systemmonitor“ (8 Sensoren, 1 Bild/s).

| Zustand | RAM | CPU |
|---|---|---|
| Fenster offen | 45,3 MB | 0,039 % |
| Nur Infobereich | 35,6 MB | 0,039 % |

Speicher je Sensorquelle (eigenes Testprogramm, nur diese Quelle):

| Quelle | RAM |
|---|---|
| RAM, Laufzeit (Windows) | 1 MB |
| Leistungsindikatoren (CPU, Netz, GPU-Last) | 7–9 MB |
| DXGI + D3DKMT (GPU-Temperatur, -Takt, VRAM) | 1,9 MB |
| NVML (nur für Lüfter-% und Watt) | 22,6 MB |

Vorher: 142 MB im Infobereich mit fontdue (21 MB je Schriftschnitt) und NVML für alle GPU-Werte.
Ein Bild des Themes zeichnen: 2,2 ms. `de sensors --watch` (alle Sensoren, 1/s): 28,5 MB, 0,029 % CPU.

### Theme-Editor (Phase 4 Teil 3)

Gemessen am 2026-11-29 von Hand (Release, `--virtual-only`), RAM = private Bytes.

| Zustand | RAM | CPU |
|---|---|---|
| Editor offen, Vorlage „Systemmonitor“ mit Live-Werten | 56–74 MB | – |
| Nach dem Schließen des Fensters (Theme läuft weiter), 20 s | 36,6 MB | 0,07 % |

Beim Schließen gibt der Editor Sensoren, Schriftliste und ein gespeichertes Theme frei und lädt
es beim nächsten Öffnen neu. Nur ungespeicherte Änderungen bleiben im Speicher.
