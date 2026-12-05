# Display Engine – Entwurf (Architektur, UI, Phasen)

Stand: 2026-11-28 · Status: **Entwurf, wartet auf Freigabe**

## 1. Worum es geht

Display Engine ist **ein** Windows-Programm für die kleinen USB-Bildschirme im PC-Gehäuse
(TURZX, Turing Smart Screen, Thermalright und ähnliche). Es ersetzt die einzelnen
Hersteller-Apps. Diese Apps sind simpel, und jede hat ihr eigenes Theme-Format und ihren
eigenen Marktplatz. Display Engine ist quelloffen (GPL-3.0-or-later), läuft ohne Konto und
ohne Internet und sendet keine Telemetrie.

**Ziele**
- Mindestens alles, was TurzxOpenSource kann: Bilder, Diashow, Video, Hintergrund plus
  transparenter Vordergrund, lokale HTML-Szenen, Webseiten, Programmfenster, Helligkeit,
  Drehung, Einpassen, Zoom, Versatz, Wiederverbinden und Kommandozeile.
- Themes mit Live-Werten (CPU, GPU, RAM, Temperaturen, Netz, Uhr) und ein Editor dafür.
- Mehrere Displays gleichzeitig, Playlists und Profile.
- Ein eigenes offenes Theme-Format. Fremde Formate lassen sich importieren und in mehrere
  Formate exportieren, auch über einen Konverter-Bereich. Verluste beim Umwandeln werden
  offen angezeigt.
- Ein Theme kommt mit höchstens drei Klicks aufs Display.
- Verständliche Leer- und Fehlerzustände. Deutsch und Englisch.
- Möglichst viele Displays, neue Modelle als Datensatz statt als Code-Umbau.

**Nicht-Ziele (vorerst)**
- macOS. Linux ist kein Ziel, wird aber nicht unnötig verbaut.
- RGB-Steuerung sowie Lüfter- und Pumpensteuerung, auch wenn manche Displays das können.
- Ein Online-Katalog. Er kommt später als eigenes Projekt. Fremde Marktplätze werden nie
  angezapft.

**Anti-Ziele: daran wäre das Projekt gescheitert, auch wenn alles technisch läuft**
- Ein Gerät wird durch einen Befehl beschädigt, gesperrt oder verändert.
- Das Programm ist im Hintergrund spürbar, beim RAM, bei der CPU oder durch Ruckler im Spiel.
- Es liefert Hersteller-Dateien, Logos oder abgegriffene Inhalte aus.
- Es behauptet, ein Gerät sei geprüft, obwohl das niemand getan hat.

## 2. Rahmen und Entscheidungen

| Thema | Entscheidung | Von wem |
|---|---|---|
| Lizenz | GPL-3.0-or-later. Fremder GPL-Code darf mit Herkunftsangabe übernommen werden. | Nutzer |
| Sprache | Rust (stable, MSVC-Toolchain). Ausnahmen nur für Windows-APIs über das `windows`-Crate. | Nutzer |
| Rechte | **Das Programm läuft immer mit Adminrechten.** Grund: CPU-Temperatur, Lüfter usw. sollen ohne Extra-Dienst aus dem Programm selbst kommen. | Nutzer |
| Plattform | Windows 10 (22H2) und 11, x64. | Claude |
| Sensor-Dienst | Keiner. Das Programm liest selbst. | Nutzer |
| Hersteller-Dateien | Werden nie mitgeliefert. Testdaten bleiben lokal und kommen nicht ins Repo. | Nutzer |
| Befehl 110 (TURZX) | Wird zuerst gemieden. Nur falls das Video sonst schwarz bleibt: ein angekündigter Testschritt am 9,2". | Claude |
| Testberichte | Als Datei (JSON und Markdown) plus vorausgefülltes GitHub-Issue, das der Nutzer selbst abschickt. | Claude |

### Was Adminrechte nach sich ziehen

Sicherheitsregeln, die aus „läuft immer als Admin“ folgen. Die Idee stammt aus libre-panel,
der Code ist neu.

1. **Installation nach `Program Files`.** Programmdateien liegen nur dort, wo normale
   Prozesse nicht schreiben dürfen.
2. **Autostart** über eine Aufgabe in der Aufgabenplanung („bei Anmeldung, mit höchsten
   Rechten“). So erscheint beim Anmelden keine UAC-Abfrage. Ein manueller Start fragt
   einmal per UAC.
3. **Aus Nutzerordnern wird nichts ausgeführt.** Themes sind reine Daten ohne Skripte und
   ohne Pfade nach außen. Größenlimits gelten. ffmpeg, falls nötig, kommt nur aus dem
   Programmordner.
4. **Webinhalte laufen nicht mit Adminrechten.** HTML-Szenen und Webseiten führen fremdes
   JavaScript aus. Dafür startet Display Engine einen eigenen **nicht erhöhten**
   Render-Prozess, gestartet mit dem Token der Explorer-Shell, und nur, solange eine solche
   Quelle läuft. Das ist kein Dienst, sondern ein Hilfsprozess auf Zeit.
5. **Kommandozeile:** `de.exe` ist ein kleiner, nicht erhöhter Client. Er redet über eine
   Named Pipe mit dem laufenden Programm. Die Pipe ist nur für den angemeldeten Nutzer
   offen. Ohne laufende Instanz startet er das Programm (dann mit UAC).
6. **Drag & Drop:** Windows blockiert Drag & Drop vom Explorer (nicht erhöht) in Fenster mit
   Adminrechten (UIPI). Gegenmittel sind Dateiauswahl, „Ordner beobachten“ und der bekannte
   Workaround mit `ChangeWindowMessageFilterEx`. Ob das mit dem UI-Framework klappt, ist
   **ungeprüft**. Risiko in Phase 2.

## 3. Architektur

### Prozesse

```
display-engine.exe  (Admin, läuft im Hintergrund)
 ├─ Tray (Win32)              – immer da, wenige KB
 ├─ Engine                    – Geräte, Pipelines, Sensoren, Playlists, Profile
 ├─ UI-Fenster (Slint)        – nur solange offen; Schließen gibt den Speicher frei
 └─ Pipe-Server               – für de.exe und den Render-Helfer

de-render-helper.exe  (ohne Admin, nur bei HTML/Web)  – WebView2 offscreen, liefert Frames
de.exe                (ohne Admin)                     – Kommandozeile
```

### Bausteine (Cargo-Workspace)

| Crate | Aufgabe |
|---|---|
| `de-core` | Datenmodell: Displays, Quellen, Playlists, Profile, Einstellungen (TOML in `%APPDATA%\Display Engine`) |
| `de-devices` | Geräte-Katalog (Daten), Treiber je Familie, Transporte (WinUSB, Seriell, HID, später SCSI), Hotplug, Wiederverbinden, **Befehls-Allowlist**, virtuelles Display |
| `de-render` | Compositor: Ebenen, Einpassen, Zoom, Versatz, Drehung, Rahmen-Maske, Neuzeichnen nur bei Änderung (Dirty-Rects), Text und Formen (tiny-skia, Schrift-Rendering) |
| `de-media` | Bild, GIF, Diashow, Video-Dekodierung und H.264-Kodierung (Media Foundation, ffmpeg nur als Ausweichlösung) |
| `de-capture` | Programmfenster über Windows.Graphics.Capture; Anbindung an den Render-Helfer |
| `de-sensors` | Sensoren: Last, RAM, Netz, Uhr (Windows-APIs), GPU (NVML, D3DKMT), CPU-Temperatur und Lüfter über PawnIO (siehe Risiken) |
| `de-theme` | Eigenes Format `.detheme`: Schema, Validierung, Laden und Speichern |
| `de-convert` | Import und Export fremder Formate mit **Verlustbericht** |
| `de-ui` | Slint-Oberfläche, Tray, geführte Tour, Hilfe, Übersetzungen |
| `de-cli` | `de.exe` |
| `de-testkit` | Testassistent, Testbilder, Berichte |

### Datenfluss je Display

```
Quelle(n) ──▶ Compositor ──▶ Encoder (PNG/JPEG/H.264/RGB565) ──▶ Treiber ──▶ Transport
  ▲  Sensor-Snapshot           │ nur bei Änderung              Allowlist     USB/Seriell
  └─ Theme / Playlist          └─ Vorschau im UI (gleiches Bild)
```

Die Vorschau im UI zeigt **dasselbe Bild**, das ans Display geht, aus demselben Compositor.

### Geräte: Katalog, Treiber, Sicherheit

- **Katalog als Daten:** `catalog/*.toml`, eine Datei je Modell. Sie enthält Hersteller,
  Name, VID:PID, Treiberfamilie, Bildspeicher-Größe, sichtbaren Bereich, JPEG-Breite,
  Fähigkeiten (PNG, JPEG, H.264, Helligkeit), Ausrichtung des Panels, **Status** und
  **Quellen**.
  - **Status:** `bestätigt` heißt, mit Display Engine am Gerät geprüft. `extern bestätigt`
    heißt, ein anderes Projekt hat es geprüft, mit Link. `ungeprüft` heißt, es gibt nur
    Doku oder Aufzeichnungen.
  - Ein neues Modell einer bekannten Familie braucht nur eine neue TOML-Datei.
- **Treiber** gibt es je Familie: zuerst TURZX USB (Win207/V1.x), dann Turing seriell
  Rev. A–D, WeAct, Thermalright (HID, Bulk), BeadaPanel und weitere.
  - Jeder Treiber kennt nur eine feste Liste von Befehlen als Rust-Enum.
  - Es gibt **keine Funktion, die beliebige Bytes schickt.**
  - Firmware-, Datei-, Speicher-, Werkstest- und Konfigurationsbefehle sind gar nicht erst
    eingebaut.
  - Beim TURZX ausgeschlossen: 11 (nur als Notfall-Neustart nach Rückfrage), 12, 13, 38–42,
    98–100, 125, 150, 246, 252, 253, Raw-Kanal.
- **Zustimmung:** Ein Gerät mit Status `ungeprüft` wird erst beschrieben, wenn der Nutzer
  zugestimmt hat. Die Zustimmung gilt je Seriennummer und lässt sich zurücknehmen. Vorher
  wird nur gelesen: die Kennung vom USB-Bus.
- **Virtuelles Display:** Es ist eine eigene Treiberfamilie für jede Katalog-Größe. Es zeigt
  das Bild in einem Fenster mit Rahmen-Maske. Zusätzlich lassen sich die **echten**
  Treiber-Encoder gegen einen Schein-Transport laufen. So wird mitgeschnitten, welche
  Pakete ans Gerät gingen. Damit sind Tests ohne Hardware möglich.
- **9,2" (PID 0092):** Bildspeicher 480×1920 für PNG. JPEG wird 464 breit verschickt. Der
  sichtbare Bereich (etwa 462) wird mit einem Lineal-Testbild am Gerät gemessen und dann
  in den Katalog eingetragen. Gedreht wird immer am PC, nie mit Befehl 13.

### Sensoren (das Programm liest selbst, mit Adminrechten)

| Wert | Quelle | Status |
|---|---|---|
| CPU-Last je Kern, RAM, Uptime | `NtQuerySystemInformation`, `GlobalMemoryStatusEx` | sicher machbar |
| Netz ↑/↓, Laufwerke belegt/frei | `GetIfTable2`, `GetDiskFreeSpaceEx` | sicher machbar |
| GPU-Last, VRAM (alle Hersteller) | D3DKMT-Statistik (wie der Task-Manager) | Machbarkeit prüfen |
| NVIDIA-Temperatur, Takt, Lüfter, Leistung | NVML (wird mit dem Treiber installiert) | machbar |
| AMD-GPU-Werte | ADLX | später, aufwendig |
| CPU-Temperatur, -Leistung, -Takt; Mainboard und Lüfter | PawnIO-Treiber und eigene Rust-Anbindung (wie LibreHardwareMonitor) | **zu prüfen:** Lizenz, Installation und Signatur von PawnIO, Aufwand je CPU-Familie. WinRing0 kommt nicht infrage (als verwundbar bekannt). |
| Laufwerks-Temperaturen | SMART über `DeviceIoControl` | machbar mit Admin |

Gelesen werden nur Sensoren, die ein aktives Theme braucht, und nur so oft, wie es sie
braucht. Referenz-PC des Nutzers: Ryzen 7 5700X3D und RTX 5060 Ti. Die ersten
CPU-Temperaturen kommen also für AMD Zen 3.

### Eigenes Theme-Format `.detheme`

- **Aufbau:** Ein ZIP mit `theme.json`, `assets/` und `preview.png`. Das Schema ist
  versioniert und als JSON-Schema im Repo, damit andere Programme es lesen können.
- **Inhalt:** Metadaten (Name, Autor, Lizenz, Tags), Leinwand (Referenzgröße und
  Ausrichtung) und eine Ebenenliste. Mögliche Ebenen: Bild, Diashow, Video, HTML-Szene,
  Webseite, Programmfenster, Text, Sensorwert, Balken, Ring, Graph, Uhr, Form.
- **Positionen:** Relativ zur Leinwand mit Ankern, damit ein Theme auf andere Größen
  passen kann.
- **Sensornamen:** Standardisiert wie `cpu.load`, `gpu.temp`, `net.down`.
- **Formatierung:** Feste Muster statt freier Format-Strings.
- **Fremde Inhalte:** Kein Skript, keine absoluten Pfade. HTML-Szenen sind die einzige
  Ausnahme mit JavaScript und laufen im nicht erhöhten Helfer.
- **Getrennt vom Theme:** Einstellungen je Display (Helligkeit, Drehung, Einpassen, Zoom,
  Versatz) liegen beim Display, nicht im Theme.

### Konverter

Jeder Importer und Exporter liefert neben dem Ergebnis einen **Verlustbericht**. Er führt
jedes Element mit „übernommen“, „angenähert“ oder „verloren“ und einem Grund auf. Die
Oberfläche zeigt den Bericht vor dem Speichern an.

| Format | Import | Export | Phase | Grundlage |
|---|---|---|---|---|
| TURZX `.turtheme` (MS-NRBF) | ja, **eigener sicherer NRBF-Leser** | später, nur wenn ein Rundlauf geprüft ist | 5 | bezel-Doku, Beispiel-Themes lokal |
| turing-smart-screen-python (YAML und PNG) | ja | ja | 5 | Repo und Wiki |
| TURZX 3,5" seriell `.data` | ja | nein | 5 | TurzxOpenSource (MIT) |
| libre-panel `theme.json`, bezel `.bezeltheme` | ja | prüfen | 7 | deren Doku (GPL) |
| Thermalright TRCC | prüfen | prüfen | 7 | trcc-linux |
| AIDA64 / InfoPanel SensorPanel | prüfen | nein | später | InfoPanel |

`.turtheme` wird nie mit .NET deserialisiert. Der Leser liest nur die bekannten Datensätze,
mit Größen- und Tiefenlimits, und bricht bei allem Unbekannten mit einer klaren Meldung ab.

## 4. Oberfläche

Aussehen wie SignalRGB: dunkel, große Vorschauen, kräftiger Akzent, jede Änderung wirkt
sofort. Aufbau wie Wallpaper Engine. Bedienelemente nach dem Vorbild von SpeedScan Manager:
Einstellungskarten, Schalter, Auswahlkacheln, Tray-Menü, geführte Tour und eingebaute
Hilfe. Mockup: `docs/design/ui-entwurf.html`.

```
┌ Display Engine ─[Bibliothek][Editor][Konverter][Geräte]────────[● 9,2" TURZX ▾]─┐
│ Filter       │  Kachelraster (Seitenverhältnis des Displays)   │ Vorschau (echt) │
│ Typ          │  ┌────┐ ┌────┐ ┌────┐ ┌────┐                     │ ┌─────────────┐ │
│ Passend ✓    │  │    │ │    │ │    │ │ +  │                     │ └─────────────┘ │
│ Ausrichtung  │  └────┘ └────┘ └────┘ └────┘                     │ Karten: Anzeige,│
│ Herkunft     │                                                  │ Ebenen, Werte   │
│ Tags         │                                                  │ [ Anzeigen ]    │
├──────────────┴──────────────────────────────────────────────────┴─────────────────┤
│ ▶ Playlist „Abend“  ◀ ❚❚ ▶  ⏱ 5 min   ☀ 70 %                      [Playlist …]    │
└───────────────────────────────────────────────────────────────────────────────────┘
```

- **Drei Klicks:**
  1. Display oben rechts wählen. Ist nur eines angeschlossen, ist es schon gewählt.
  2. Kachel anklicken.
  3. „Anzeigen“ klicken. Ein Doppelklick auf die Kachel geht direkt.
- **Reiter:** Bibliothek, Editor, Konverter, Geräte (mit Testassistent und
  Status-Kennzeichen), Einstellungen über das Zahnrad.
- **Leerzustände:**
  - *Kein Display gefunden:* drei Prüfschritte, nämlich Hersteller-App beenden, Kabel
    prüfen, Gerät in der Liste suchen. Dazu ein Knopf „Virtuelles Display öffnen“.
  - *Bibliothek leer:* „Bild, Video oder Ordner hinzufügen“ und „Theme importieren“.
- **Fehlerzustände:** Klartext, was passiert ist, was man tun kann, und ein Knopf dafür.
  Technische Details sind aufklappbar.
- **Tray-Menü** wie in SpeedScan Manager:
  - Kopf mit Name und Display-Status
  - je Display ein Untermenü (Theme, Helligkeit, Pause)
  - Bibliothek öffnen, Hilfe, Beenden
- **Sprachen:** DE und EN als JSON-Dateien, wie in SpeedScan Manager. Alle Texte,
  Grafiken und Icons sind eigene, keine Assets der Vorbilder.

**UI-Framework: Slint** (eigene Wahl). Es ist nativ, rendert mit GPU oder in Software und
hat einen kleinen Speicherbedarf. Mit einer deklarativen Sprache lassen sich eigene
Bedienelemente sauber bauen, und die Lizenz ist GPL-3.0-kompatibel.
- *Verworfen:* WebView2/Tauri, weil schon das Fenster etwa 100–200 MB und mehrere Prozesse
  bräuchte.
- *Verworfen:* egui, weil das polierte Aussehen dort schwerer zu erreichen ist.

## 5. Messbare Ziele (Referenz-PC: Ryzen 7 5700X3D, 48 GB)

Gemessen wird mit dem eingebauten Befehl `de bench`: Private Bytes und CPU-Zeit über 60 s
nach 30 s Aufwärmen, Fenster geschlossen, alle Prozesse von Display Engine zusammen.

| Zustand | RAM (privat) | CPU (Anteil am ganzen PC) |
|---|---|---|
| Nur Tray, kein Display | ≤ 20 MB | ≤ 0,05 % |
| 1 Display, Bild oder Diashow | ≤ 35 MB | ≤ 0,2 % |
| 1 Display, Sensor-Theme, 1 Update/s | ≤ 40 MB | ≤ 0,5 % |
| 1 Display, Video-Hintergrund 25 fps (9,2") | ≤ 90 MB | ≤ 2 % |
| HTML-Szene oder Webseite live (mit Helfer) | ≤ 250 MB | ≤ 4 % |
| UI-Fenster offen | ≤ 150 MB | Leerlauf ≤ 0,5 % |
| Nach dem Schließen des Fensters | binnen 10 s zurück auf den Hintergrundwert | |
| Start bis erstes Bild am Display | ≤ 1,5 s | |

Zum Vergleich: libre-panel 0.9 nennt für den 12,3" mit 25 fps 92–104 MB und 7–33 % eines
Kerns. Die Ziele sind **Vorgaben, keine Messwerte**. Jede Phase meldet die echten Zahlen.

## 6. Phasenplan

Jede Phase endet mit etwas Lauffähigem, Screenshots der Oberfläche und nummerierten
Testschritten für dein 9,2".

| Phase | Inhalt | Ergebnis |
|---|---|---|
| **0 Fundament** | Rust einrichten, Workspace, Katalog-Format, virtuelles Display, Compositor (Einpassen, Zoom, Versatz, Drehung), `de bench`, CI-Tests | `de show bild.png --virtual 9.2` zeigt das Bild im Fenster mit Rahmen-Maske, mit Messwerten |
| **1 Erstes echtes Display** | TURZX-USB-Treiber mit Allowlist: Hallo (10), PNG (102), JPEG (101), Helligkeit (14); Wiederverbinden, Hotplug; Testassistent v1 mit Lineal-, Farb- und Ausrichtungsbildern | Bild aufs 9,2"; sichtbare Breite gemessen und eingetragen |
| **2 Oberfläche** | Slint-Fenster nach Mockup, Tray, Bibliothek mit Kacheln, Filter, Eigenschaften, Display-Auswahl, DE/EN, Leer- und Fehlerzustände | Bild in ≤ 3 Klicks aufs Display |
| **3 Medien** | Diashow, GIF, Video-Hintergrund (H.264-Ebene) mit transparentem Vordergrund, HTML-Szenen und Webseiten (Helfer ohne Admin), Programmfenster | Alles aus TurzxOpenSource außer Sensoren |
| **4 Sensoren und Themes** | Sensoren (ohne PawnIO, dann mit PawnIO für Zen 3), `.detheme`, Widgets, Editor | Eigenes Sensor-Theme live am Display |
| **5 Konverter** | `.turtheme`-, Turing-YAML- und `.data`-Import, Export nach YAML, Konverter-Reiter mit Verlustbericht | Fremd-Themes laufen, Verluste sichtbar |
| **6 Mehrere Displays** | Mehrere Displays, Playlists, Profile, Autostart, Kommandozeile vollständig | Zwei virtuelle und ein echtes Display parallel |
| **7 Mehr Hardware** | Turing seriell Rev. A–D, WeAct, Thermalright, BeadaPanel … (alle `ungeprüft`), Testassistent mit Bericht und Issue, geführte Tour, Hilfe | Fremde Nutzer können ihr Gerät prüfen |
| später | Gemeinsamer Theme-Katalog, AMD-GPU über ADLX, weitere Formate | |

## 7. Risiken und offene Punkte

1. **Flüssiges Video am 9,2" ohne Befehl 110.** TurzxOpenSource und libre-panel beschreiben
   unterschiedliche Startfolgen. Wird in Phase 3 geprüft; 110 nur nach Ankündigung.
2. **H.264 aus Media Foundation:** Ob der Decoder im Panel diese Streams nimmt (Profil,
   Annex B, Wertebereich), ist ungeprüft. Ausweichlösung: ffmpeg aus dem Programmordner.
3. **PawnIO:** Lizenz, Weitergabe und Installation sind zu klären, bevor CPU-Temperaturen
   eingeplant sind.
4. **Drag & Drop in ein Admin-Fenster** (siehe 2.6).
5. **WebView2 offscreen mit Transparenz:** Weg und Kosten werden zu Beginn von Phase 3 mit
   einem kurzen Versuch geklärt.
6. **Hersteller-App läuft:** Sie belegt das Gerät exklusiv. Display Engine erkennt das und
   sagt es im Klartext.
7. **Thermalright** nutzt teils USB-Massenspeicher (SCSI). Das wird erst in Phase 7 mit
   Testern angegangen.

## 8. Dem Bauenden überlassen

Crate-Auswahl im Detail (USB: `nusb`; Seriell: `serialport`; Bild: `image`, `png`,
`jpeg-encoder`; Zeichnen: `tiny-skia`; Schrift: `cosmic-text` oder `fontdue`), Ordnerstruktur
im Repo, Aufbau der Tests, Pipe-Protokoll und Log-Format.
