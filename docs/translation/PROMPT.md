# Übersetzung

## Am einfachsten: Skript mit lokaler KI (Magnitude oder Ollama)

Agenten in VS Code (Cline, Kilo Code usw.) verlieren mit lokalen Modellen bei 1100 Texten leicht
den Faden. `tools/translate.py` macht das ohne Agent: es schickt die Texte in Paketen an die
lokale KI, prüft jede Antwort (Schlüssel, Platzhalter, Uhr-Listen) und speichert nach jedem
Paket. Ein Abbruch ist kein Problem, ein neuer Start macht weiter.

```
python tools/translate.py                      # alle 12 Sprachen nacheinander, über Magnitude
python tools/translate.py --lang fr            # nur eine
python tools/translate.py --backend ollama --model qwen3.6:35b-a3b
python tools/translate.py --list-models
```

Magnitude: Adresse `http://127.0.0.1:10100/inference/v1`, das Modell muss geladen sein. Den
API-Schlüssel liest das Skript aus `MAGNITUDE_API_KEY`, aus `tools/translate.key` (steht in
`.gitignore`, **nie einchecken**) oder aus `~/.magnitude/config.json`.

Danach `cargo test --offline -p de-ui --test i18n` und `cargo test --offline -p de-setup`.

## Prompt für eine andere KI


Dieser Prompt ist für ein Sprachmodell gedacht, das das ganze Repository sieht und Dateien
schreiben kann. Kopiere alles ab „Auftrag“ in den Chat. Pro Durchgang **eine** Sprache, damit
die Ausgabe nicht abreißt.

---

## Auftrag

Du übersetzt die Oberfläche von **Display Engine**: eine Windows-App für kleine USB-Displays
im PC-Gehäuse (Sensoren wie CPU-Temperatur, Uhr, Themes, Bilder, Videos). Die Nutzer sind
PC-Bastler. Quelle ist Deutsch, Englisch dient als Vergleich.

**Zielsprache:** `<SPRACHE>`, Dateicode `<CODE>`. Mögliche Werte:

| Code | Sprache |
|---|---|
| `es` | Spanisch |
| `fr` | Französisch |
| `it` | Italienisch |
| `ja` | Japanisch |
| `ko` | Koreanisch |
| `nl` | Niederländisch |
| `pl` | Polnisch |
| `pt-BR` | Portugiesisch (Brasilien) |
| `ru` | Russisch |
| `tr` | Türkisch |
| `zh-CN` | Chinesisch, vereinfacht |
| `zh-TW` | Chinesisch, traditionell (Taiwan) |

### Dateien

| Quelle (nicht ändern) | Vergleich | Ziel (überschreiben) |
|---|---|---|
| `crates/de-ui/lang/de.json` (App, ca. 1100 Texte) | `crates/de-ui/lang/en.json` | `crates/de-ui/lang/<CODE>.json` |
| `crates/de-setup/lang/de.json` (Installer, ca. 100 Texte) | `crates/de-setup/lang/en.json` | `crates/de-setup/lang/<CODE>.json` |

Jede Datei ist ein flaches JSON-Objekt aus Schlüssel und Text. Die Zieldateien enthalten jetzt
`{}`.

### Regeln

1. **Schlüssel genau übernehmen.** Erfinde keine neuen und benenne keine um. Die Reihenfolge
   ist wie in `de.json`. Ein Schlüssel, den du nicht sicher übersetzen kannst, fehlt besser.
   Dann erscheint dort Englisch.
2. **Platzhalter in geschweiften Klammern bleiben unverändert**, z. B. `{name}`, `{n}`,
   `{err}`, `{file}`, `{old}` und `{new}`. Jeder Platzhalter der Quelle steht genau so auch in
   der Übersetzung. Die Stelle im Satz darf sich ändern.
3. **Nicht übersetzen:**
   - Produkt- und Markennamen: Display Engine, PawnIO, TURZX, Turing, turing-smart-screen,
     libre-panel, Bezel, Wallpaper Engine, Open-Meteo, Windows, Discord, GitHub, NVIDIA,
     AMD, Intel, ASUS, Nuvoton.
   - Dateiendungen und Dateinamen, z. B. `.detheme`, `.turtheme`, `.data`, `theme.yaml`
     oder `.mp4`.
   - Einheiten und Kürzel: °C, °F, %, MHz, GHz, MB, GB, MB/s, U/min (→ übliche Schreibweise
     der Zielsprache, z. B. RPM), FPS, CPU, GPU, RAM, VRAM, USB, HDR.
   - Tastennamen und Zeichen wie `…`, `→`, `·`, `″`.
4. **Kurz bleiben.** Die meisten Texte sind Knöpfe, Reiter, Spaltenköpfe oder kurze Hinweise.
   Die Übersetzung soll höchstens etwa 30 % länger sein als das Englische. Schlüssel auf
   `.title`, `.tab`, `.btn` oder `.short` und Texte unter 25 Zeichen sind
   Beschriftungen. Nimm dafür das kürzeste übliche Wort.
5. **Ton:** freundlich und direkt, in der Du-Form, wo die Sprache das bei Software üblich
   macht (es, it, nl, pl, pt-BR, tr: du-Form; fr: vous; ja, ko, zh: neutral-höflich wie
   Windows). Keine Werbesprache. Fachbegriffe so, wie Windows sie in der Zielsprache nennt
   (z. B. „Infobereich“, „Autostart“, „Administrator“).
6. **Zeilenumbrüche** (`\n`) und Aufzählungszeichen der Quelle übernimmst du.
7. **Gültiges JSON** in UTF-8 ohne BOM. Anführungszeichen im Text werden escaped (`\"`) oder
   durch die typografischen der Zielsprache ersetzt.

### Sonderfälle in `crates/de-ui/lang/de.json`

- `clock.days`: 7 Wochentage, **mit Sonntag beginnend**, durch Komma getrennt, ohne
  Leerzeichen.
- `clock.days_short`: dieselben 7 als Kurzform.
- `clock.months`: 12 Monatsnamen, durch Komma getrennt (bei Sprachen mit Fällen die Form,
  die nach einer Zahl im Datum steht, z. B. Polnisch „stycznia“, Russisch „января“).
- `clock.date_short`: Kurzdatum der Zielsprache aus den Bausteinen `{d}` (Tag, 2-stellig),
  `{m}` (Monat, 2-stellig) und `{y}` (Jahr, 4-stellig), z. B. `{d}/{m}/{y}` oder
  `{y}/{m}/{d}`.
- `clock.date_long`: langes Datum aus `{weekday}`, `{day}` (Tag ohne führende Null) und
  `{month}` (Monatsname), z. B. Englisch `{weekday}, {month} {day}` oder Japanisch
  `{month}{day}日（{weekday}）`.
- `sensor.*`: Namen von Messwerten (z. B. „CPU-Temperatur“). Sie sind kurz und stehen in
  Listen.
- Schlüssel, die mit `_` beginnen, gibt es in der Quelle nicht. Lege keine an.

### So gehst du vor

1. Lies `de.json` und `en.json`. Wenn ein Text ohne Zusammenhang unklar ist, such den
   Schlüssel im Code (`crates/de-ui/ui/*.slint`, `crates/de-ui/src/**/*.rs`,
   `crates/de-setup/ui/setup.slint` und `crates/de-setup/src/*.rs`). Dort siehst du, ob er
   auf einem Knopf, in einer Überschrift oder in einer Meldung steht.
2. Übersetze **in Blöcken von etwa 150 Schlüsseln**, nach Präfix gruppiert (`app.`,
   `lib.`, `ed.`, `cv.`, `set.` usw.). Hänge jeden Block an die Zieldatei an, bis alle
   Schlüssel da sind. Gib die Datei nicht in einem Stück aus.
3. Prüf am Ende selbst:
   - Gleiche Anzahl Schlüssel wie in `de.json`.
   - Keine fremden Schlüssel.
   - Platzhalter vollständig.
   - 7, 7 und 12 Namen in den Listen von `clock.*`.
4. Wenn du Befehle ausführen kannst:
   ```
   cargo test --offline -p de-ui --test i18n
   cargo test --offline -p de-setup
   ```
   Beide Befehle müssen grün sein. Die Tests prüfen JSON, Schlüssel, Platzhalter und die
   Uhr-Listen.

### Nicht dein Auftrag

- Ändere nichts außer den beiden Zieldateien. Kein Code, keine `de.json` und keine
  `en.json`.
- Diese Texte kommen nicht aus den Sprachdateien und bleiben vorerst Englisch:
  - Konverter-Berichte
  - Meldungen des Theme-Servers
  - die README

---

## Für den Entwickler: was danach passiert

- In der Sprachauswahl (Einstellungen und Installer) erscheint eine Sprache erst, wenn
  **mindestens 90 %** ihrer Texte übersetzt sind. Halbfertige Dateien schaden also nicht.
- Beim ersten Start nehmen App und Installer die Windows-Sprache, wenn sie übersetzt ist.
  Sonst nehmen sie Englisch.
- Fehlende Texte fallen auf Englisch zurück, für Deutsch auf Deutsch.
- Diese Texte sind bei allen Sprachen außer Deutsch einheitlich Englisch:
  - Konverter-Berichte
  - Meldungen des Theme-Servers
  - Wetterbeschreibung und Ortssuche
  - Zahlenformat (Dezimalpunkt; das Dezimalkomma gibt es nur bei Deutsch)
