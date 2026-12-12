# Theme-Sammlung für „Entdecken“ (`index.json`)

„Entdecken“ zeigt Themes aus einem öffentlichen GitHub-Repository. Zum Herunterladen braucht es
kein Konto und keine Bezahlung, und außer GitHub ist kein Server beteiligt. Display Engine liest eine Datei `index.json`
und lädt Vorschaubilder und `.detheme`-Dateien, die neben ihr liegen.

Standardadresse (beim Bauen änderbar mit `DE_STORE_URL`, die Repository-Seite mit
`DE_STORE_PAGE`):

```
https://raw.githubusercontent.com/VeridonNetzwerk/display-engine-themes/main/index.json
```

## Teilen

Eigene Themes kommen über einen kleinen Server in die Sammlung (Quelltext und Einrichtung im
Theme-Repository unter `server/`). In Display Engine: Bibliothek → Theme → „Auf „Entdecken“
teilen …“.

1. **Anmelden** mit dem GitHub-Gerätecode-Verfahren. Die Client ID liefert der Server
   (`GET /api/config`); der Scope ist leer, das Programm liest nur den öffentlichen Namen. Das
   Token liegt in der Windows-Anmeldeinformationsverwaltung (Ziel `DisplayEngine/GitHub`).
2. **Hochladen:** `POST /api/submissions`, Body ist die `.detheme`-Datei mit `preview.png`,
   Angaben in den Kopfzeilen `X-DE-Title`, `X-DE-Description`, `X-DE-Tags`, `X-DE-Category`,
   `X-DE-License` (Prozent-kodiert), Anmeldung per `Authorization: Bearer`. Der Server prüft Konto (Alter,
   Sperre, Limits) und Datei; Fehler kommen als JSON mit `message` und `message_en`.
3. **Stand:** `GET /api/submissions` listet die eigenen Einreichungen (wartend, freigegeben,
   abgelehnt mit Grund).
4. **Freigabe von Hand** im Dashboard des Servers. Erst dann schreibt der Server
   `themes/<id>.detheme`, `previews/<id>.png` und `meta/<id>.json` ins Repository, und ein
   Workflow baut `index.json` neu.

Standardadresse des Servers: `https://themes.tabemono.me`, beim Bauen änderbar mit
`DE_SHARE_URL`. Nur HTTPS.

## Aufbau des Repositorys

```
index.json            wird aus meta/ gebaut
meta/<id>.json        ein Eintrag wie unten
themes/<id>.detheme
previews/<id>.png
previews/sized/<id>-<Breite>.jpg   verkleinerte Vorschaubilder (320, 640, 1280 px), von tools/index.py
previews/<id>.gif                  Vorschau-Animation (freiwillig), vom Server aus dem Upload genommen
```

Einträge dürfen weitere Felder haben (der Server schreibt z. B. `submitted_by`);
Display Engine ignoriert sie.

## `index.json`

```json
{
  "format": 1,
  "themes": [
    {
      "id": "nachtstadt",
      "title": "Nachtstadt",
      "author": "Beispiel",
      "description": "Uhr und CPU-Last vor einer Stadt bei Nacht.",
      "display": "turzx-92",
      "width": 1920,
      "height": 462,
      "tags": ["uhr", "dunkel"],
      "category": "minimal",
      "file": "themes/nachtstadt.detheme",
      "preview": "previews/nachtstadt.png",
      "size": 1834221,
      "sha256": "…64 Hex-Zeichen…",
      "license": "CC-BY-4.0",
      "added": "2026-11-30"
    }
  ]
}
```

| Feld | Pflicht | Bedeutung |
|---|---|---|
| `format` | ja | immer `1`; andere Werte werden abgelehnt |
| `id` | ja | a–z, A–Z, 0–9, `-`, `_`, höchstens 64 Zeichen, eindeutig (Doppelte fallen weg) |
| `file` | ja | relativer Pfad zur `.detheme`-Datei |
| `sha256` | ja | SHA-256 der `.detheme`-Datei (Kleinbuchstaben oder Großbuchstaben) |
| `title`, `author`, `description`, `license` | – | Text (gekürzt auf 80 / 60 / 1000 / 60 Zeichen) |
| `display` | – | Katalog-Kennung des Displays, für das es gemacht ist; leer heißt „beliebig“ |
| `width`, `height` | – | Größe in Pixeln, für „Nur passend für mein Display“ und den Filter „Displaygröße“. Fehlen sie, gilt die Bildspeichergröße von `display`. Hoch- und Querformat zählen gleich; Auflösungen mit gleicher langer Seite und höchstens 4 % Unterschied an der kurzen gehören zusammen (480×1920 und 464×1920: 8,8″ und 9,2″). Ohne Größe passt ein Theme in jede Größe. |
| `tags` | – | höchstens 12 Stichwörter |
| `category` | – | eine von `gaming`, `anime`, `scifi`, `monitor`, `minimal`, `nature`, `vehicles`, `abstract`, `other`. Fehlt sie oder ist sie unbekannt, leitet Display Engine sie aus Stichwörtern und Titel ab (sonst `other`). „Entdecken“ zeigt die Kategorien links mit Anzahl. |
| `details` | – | Antworten aus dem Fragebogen beim Teilen, z. B. `{"anime": "Naruto", "character": "Itachi", "color": "red"}`. Schlüssel je Kategorie: gaming `game`, `character`; anime `anime`, `character`; scifi `franchise`, `character`; monitor `hardware`; minimal und abstract `style`; nature `motif`; vehicles `brand`, `model`; other `subject`; bei allen `color`: bekannte Farben als Schlüssel (`black`, `white`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`, `pink`, `colorful`), sonst freier Text wie bei den übrigen Fragen. Mehrere Antworten je Frage stehen kommagetrennt im Text (`"anime": "Naruto, One Piece"`, `"color": "red, blue"`), höchstens 6 je Frage und je Antwort höchstens 60 Zeichen; doppelte und Unbekanntes fallen weg. Ein Theme zählt in den Filtern bei jeder seiner Antworten. Die erste Frage der Kategorie ist in „Entdecken“ ein Unterfilter, die Farbe ein eigener Filter; die Suche findet alle Antworten. |
| `preview` | – | relativer Pfad zu einem PNG- oder JPEG-Vorschaubild |
| `preview_size` | – | `[Breite, Höhe]` des Vorschaubilds, damit die Vollansicht den Platz kennt, bevor das Bild geladen ist |
| `sized` | – | verkleinerte Vorschaubilder, Breite → relativer Pfad, z. B. `{"320": "previews/sized/nachtstadt-320.jpg"}`. Display Engine lädt nur das kleinste, das für die Kachel bzw. die Vollansicht breit genug ist (sonst `preview`), und nur für die sichtbare Seite. Gespeichert wird kein Bild. |
| `anim` | – | kurze Vorschau-Animation (GIF, z. B. `previews/nachtstadt.gif`, höchstens 4 MB und 1024 px). Display Engine erzeugt sie beim Teilen selbst (etwa 3 s, 12 Bilder/s, lange Seite 640 px, Sensoren mit Beispielwerten) und legt sie als `preview.gif` in die hochgeladene Datei; der Server nimmt sie dort heraus. In „Entdecken“ läuft nur die Animation der Kachel unter der Maus, sonst die des gewählten Themes; Bilder bleiben nur im Speicher. |
| `size` | – | Größe in Bytes (nur zur Anzeige) |
| `added` | – | Datum `JJJJ-MM-TT`, für „Neueste zuerst“ |
| `ported_from`, `original_author` | – | nur bei umgewandelten Themes: Ursprungsformat (z. B. `TURZX (.turtheme)`) und Urheber des Originals (je höchstens 100 Zeichen) |
| `fork_of` | – | nur bei Forks: Vorbild als `{"id", "title", "author"}` (`id` leer, wenn das Vorbild nicht in „Entdecken“ ist) |

### Begriffsgruppen (`terms`)

Neben `themes` kann `index.json` ein Feld `terms` haben: dieselbe Sache in mehreren Sprachen und
Schreibweisen. Es kommt aus `terms.json` im Theme-Repository, das die Theme-Prüfung auf der Seite
„Begriffe“ pflegt.

```json
"terms": [
  {"id": "darkblue", "names": {"de": "Dunkelblau", "en": "Dark blue"}, "aliases": ["navy", "Marineblau"]}
]
```

| Feld | Bedeutung |
|---|---|
| `id` | Kennung, `a-z`, `0-9`, `-`, höchstens 64 Zeichen |
| `names` | Name je Sprache (Codes wie die Sprachdateien: `de`, `en`, `es`, `fr`, `it`, `ja`, `ko`, `nl`, `pl`, `pt-BR`, `ru`, `tr`, `zh-CN`, `zh-TW`), je höchstens 60 Zeichen |
| `aliases` | weitere Schreibweisen in beliebiger Sprache, auch Denglisch und Tippvarianten (höchstens 40) |

Verglichen wird ohne Groß- und Kleinschreibung, Akzente, Leer- und Satzzeichen (ä = ae, ß = ss).
Jede Schreibweise gehört zu höchstens einer Gruppe.

Was Nutzer in `details` und `tags` eintragen, bleibt unverändert. Display Engine nutzt die
Gruppen so:

- **Suche:** Gesucht wird in allen Namen und Schreibweisen der Gruppe, egal welche Sprache
  eingestellt ist.
- **Filter:** Antworten derselben Gruppe zählen zusammen.
- **Anzeige:** Gezeigt wird der Name in der eingestellten Sprache, sonst der englische, sonst
  die Antwort, wie sie getippt wurde.

Ältere Versionen ignorieren das Feld.

## Was Display Engine prüft

- Nur HTTPS. Pfade dürfen nicht mit `/` beginnen und kein `..`, `\`, `:`, `?` oder `#`
  enthalten. Einträge mit ungültiger `id`, ungültigem Pfad, fehlender Prüfsumme oder einer
  Datei, die nicht auf `.detheme` endet, fallen weg.
- Größengrenzen: Liste 2 MB, Vorschaubild 3 MB, Theme 64 MB; höchstens 2000 Einträge.
- Eine heruntergeladene Datei muss die angegebene SHA-256-Prüfsumme haben und als `.detheme`
  gültig sein (dieselbe Prüfung wie beim Hinzufügen einer Datei). Erst dann wird sie im
  Datenordner unter `Entdecken/<id>.detheme` gespeichert und in die Bibliothek aufgenommen.

## Bewertungen

Likes und Dislikes stehen nicht in `index.json`, sondern kommen vom Freigabe-Server:
`GET /api/votes` (für jeden lesbar) und `POST /api/votes` (nur mit GitHub-Anmeldung, eine Stimme
pro Konto und Theme). Einzelheiten in `server/README.md` des Theme-Repositorys.
