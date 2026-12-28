# Theme Collection for "Discover" (`index.json`)

"Discover" shows themes from a public GitHub repository. Downloading them requires
no account and no payment, and no server other than GitHub is involved. Display Engine reads a file `index.json`
and loads preview images and `.detheme` files located alongside it.

Default address (changeable at build time with `DE_STORE_URL`, the repository page with
`DE_STORE_PAGE`):

```
https://raw.githubusercontent.com/VeridonNetzwerk/display-engine-themes/main/index.json
```

## Sharing

Your own themes enter the collection via a small server (source code and setup in the
theme repository under `server/`). In Display Engine: Library → Theme → "Share on "Discover"
…".

1. **Sign in** using the GitHub device code flow. The client ID is provided by the server
   (`GET /api/config`); the scope is empty, the program only reads the public name. The
   token is stored in the Windows Credential Manager (target `DisplayEngine/GitHub`).
2. **Upload:** `POST /api/submissions`, body is the `.detheme` file with `preview.png`,
   details in the headers `X-DE-Title`, `X-DE-Description`, `X-DE-Tags`, `X-DE-Category`,
   `X-DE-License` (percent-encoded), sign-in via `Authorization: Bearer`. The server checks the account (age,
   ban, limits) and the file; errors come as JSON with `message` and `message_en`.
3. **Status:** `GET /api/submissions` lists your own submissions (pending, approved,
   rejected with reason).
4. **Manual approval** in the server dashboard. Only then does the server write
   `themes/<id>.detheme`, `previews/<id>.png` and `meta/<id>.json` into the repository, and a
   workflow rebuilds `index.json`.

Default server address: `https://themes.tabemono.me`, changeable at build time with
`DE_SHARE_URL`. HTTPS only.

## Repository layout

```
index.json            built from meta/
meta/<id>.json        an entry like below
themes/<id>.detheme
previews/<id>.png
previews/sized/<id>-<width>.jpg   downscaled previews (320, 640, 1280 px), by tools/index.py
previews/<id>.gif                  preview animation (optional), taken from the upload by the server
```

Entries may have additional fields (the server writes e.g. `submitted_by`);
Display Engine ignores them.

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
      "sha256": "…64 hex characters…",
      "license": "CC-BY-4.0",
      "added": "2026-11-30"
    }
  ]
}
```

| Field | Required | Meaning |
|---|---|---|
| `format` | yes | always `1`; other values are rejected |
| `id` | yes | a–z, A–Z, 0–9, `-`, `_`, at most 64 characters, unique (duplicates are dropped) |
| `file` | yes | relative path to the `.detheme` file |
| `sha256` | yes | SHA-256 of the `.detheme` file (lowercase or uppercase) |
| `title`, `author`, `description`, `license` | – | text (truncated to 80 / 60 / 1000 / 60 characters) |
| `display` | – | catalog ID of the display it is made for; empty means "any" |
| `width`, `height` | – | size in pixels, for "Only fits my display" and the "Display size" filter. If missing, the image storage size of `display` applies. Portrait and landscape count the same; resolutions with the same long side and at most 4 % difference on the short side belong together (480×1920 and 464×1920: 8.8″ and 9.2″). Without a size a theme fits any size. |
| `tags` | – | at most 12 keywords |
| `category` | – | one of `gaming`, `anime`, `scifi`, `monitor`, `minimal`, `nature`, `vehicles`, `abstract`, `other`. If missing or unknown, Display Engine derives it from keywords and title (otherwise `other`). "Discover" shows the categories on the left with counts. |
| `details` | – | answers from the questionnaire when sharing, e.g. `{"anime": "Naruto", "character": "Itachi", "color": "red"}`. Key per category: gaming `game`, `character`; anime `anime`, `character`; scifi `franchise`, `character`; monitor `hardware`; minimal and abstract `style`; nature `motif`; vehicles `brand`, `model`; other `subject`; for all `color`: known colors as keys (`black`, `white`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`, `pink`, `colorful`), otherwise free text like the other questions. Multiple answers per question are comma-separated in the text (`"anime": "Naruto, One Piece"`, `"color": "red, blue"`), at most 6 per question and at most 60 characters per answer; duplicates and unknown values are dropped. A theme counts in the filters for each of its answers. The first question of the category is a sub-filter in "Discover", the color is its own filter; search finds all answers. |
| `preview` | – | relative path to a PNG or JPEG preview image |
| `preview_size` | – | `[width, height]` of the preview image, so the full view knows the space before the image is loaded |
| `sized` | – | downscaled previews, width → relative path, e.g. `{"320": "previews/sized/nachtstadt-320.jpg"}`. Display Engine loads only the smallest one that is wide enough for the tile or the full view (otherwise `preview`), and only for the visible side. No image is stored. |
| `anim` | – | short preview animation (GIF, e.g. `previews/nachtstadt.gif`, at most 4 MB and 1024 px). Display Engine generates it itself when sharing (about 3 s, 12 frames/s, long side 640 px, sensors with example values) and puts it as `preview.gif` into the uploaded file; the server takes it out there. In "Discover" only the animation of the tile under the mouse runs, otherwise that of the selected theme; images stay only in memory. |
| `size` | – | size in bytes (only for display) |
| `added` | – | date `YYYY-MM-DD`, for "Newest first" |
| `ported_from`, `original_author` | – | only for converted themes: original format (e.g. `TURZX (.turtheme)`) and author of the original (each at most 100 characters) |
| `fork_of` | – | only for forks: original as `{"id", "title", "author"}` (`id` empty if the original is not in "Discover") |

### Term groups (`terms`)

In addition to `themes`, `index.json` can have a `terms` field: the same thing in several languages
and spellings. It comes from `terms.json` in the theme repository, which maintains the theme check
on the "Terms" page.

```json
"terms": [
  {"id": "darkblue", "names": {"de": "Dunkelblau", "en": "Dark blue"}, "aliases": ["navy", "Marineblau"]}
]
```

| Field | Meaning |
|---|---|
| `id` | Identifier, `a-z`, `0-9`, `-`, at most 64 characters |
| `names` | Name per language (codes like the language files: `de`, `en`, `es`, `fr`, `it`, `ja`, `ko`, `nl`, `pl`, `pt-BR`, `ru`, `tr`, `zh-CN`, `zh-TW`), each at most 60 characters |
| `aliases` | further spellings in any language, including Denglish and typing variants (at most 40) |

Comparison is done without upper and lower case, accents, spaces and punctuation (ä = ae, ß = ss).
Each spelling belongs to at most one group.

What users enter in `details` and `tags` remains unchanged. Display Engine uses the groups as
follows:

- **Search:** The search is performed in all names and spellings of the group, regardless of which
  language is set.
- **Filter:** Answers from the same group are counted together.
- **Display:** The name in the set language is shown, otherwise the English one, otherwise the
  answer as it was typed.

Older versions ignore the field.

## What Display Engine checks

- HTTPS only. Paths must not start with `/` and must not contain `..`, `\`, `:`, `?` or `#`.
  Entries with an invalid `id`, invalid path, missing checksum or a file that does not end in
  `.detheme` are dropped.
- Size limits: list 2 MB, preview image 3 MB, theme 64 MB; at most 2000 entries.
- A downloaded file must have the specified SHA-256 checksum and be valid as `.detheme` (the same
  check as when adding a file). Only then is it saved in the data folder under
  `Entdecken/<id>.detheme` and added to the library.

## Ratings

Likes and dislikes are not stored in `index.json`, but come from the approval server:
`GET /api/votes` (readable by everyone) and `POST /api/votes` (only with GitHub sign-in, one vote
per account and theme). Details in `server/README.md` of the theme repository.
