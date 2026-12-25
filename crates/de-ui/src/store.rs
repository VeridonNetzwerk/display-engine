// SPDX-License-Identifier: GPL-3.0-or-later
//! „Entdecken“: Themes aus einem öffentlichen GitHub-Repository.
//!
//! Die Liste ist eine Datei `index.json` (Format in `docs/formats/store.md`). Geladen wird nur,
//! wenn der Nutzer „Entdecken“ öffnet oder etwas herunterlädt, nur über HTTPS und nur von der
//! festen Adresse unten. Jede Datei hat eine Größengrenze; Themes werden mit SHA-256 geprüft und
//! wie jede andere `.detheme`-Datei vor dem Hinzufügen geprüft. Geld spielt keine Rolle.

use serde::Deserialize;

/// Adresse der Liste. Beim Bauen überschreibbar mit `DE_STORE_URL=https://…/index.json`.
pub const INDEX_URL: &str = match option_env!("DE_STORE_URL") {
    Some(u) => u,
    None => {
        "https://raw.githubusercontent.com/VeridonNetzwerk/display-engine-themes/main/index.json"
    }
};

/// Seite des Repositorys (zum Hochladen eigener Themes).
pub const REPO_PAGE: &str = match option_env!("DE_STORE_PAGE") {
    Some(u) => u,
    None => "https://github.com/VeridonNetzwerk/display-engine-themes",
};

/// Server, der eigene Themes annimmt (`server/` im Theme-Repository). Beim Bauen änderbar mit
/// `DE_SHARE_URL=https://…`.
pub const SHARE_URL: &str = match option_env!("DE_SHARE_URL") {
    Some(u) => u,
    None => "https://themes.tabemono.me",
};

/// Adresse des Freigabe-Servers. Debug-Builds nehmen zum Testen `DE_SHARE_TEST_URL`.
pub fn share_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("DE_SHARE_TEST_URL") {
        return u;
    }
    SHARE_URL.to_string()
}

pub const MAX_INDEX: usize = 2 * 1024 * 1024;
pub const MAX_PREVIEW: usize = 3 * 1024 * 1024;
/// Größte Vorschau-Animation (GIF).
pub const MAX_ANIM: usize = 4 * 1024 * 1024;
pub const MAX_THEME: usize = 64 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 2000;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Index {
    pub format: u32,
    #[serde(default)]
    pub themes: Vec<Entry>,
    /// Begriffsgruppen (siehe [`crate::terms`]).
    #[serde(default)]
    pub terms: Vec<crate::terms::Group>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    /// Katalog-Kennung des Displays, für das es gemacht ist (leer: beliebig).
    pub display: String,
    pub width: u32,
    pub height: u32,
    pub tags: Vec<String>,
    /// Pfad der `.detheme`-Datei, relativ zur Liste.
    pub file: String,
    /// Vorschaubild (PNG/JPEG), relativ zur Liste.
    pub preview: String,
    pub size: u64,
    pub sha256: String,
    pub license: String,
    pub added: String,
    /// Umgewandelt aus einem fremden Format (leer: eigenes Theme) und dessen Urheber.
    pub ported_from: String,
    pub original_author: String,
    /// Erste Kategorie (siehe [`CATEGORIES`]); fehlt sie oder ist sie unbekannt, wird sie aus
    /// den Stichwörtern abgeleitet. Ältere Versionen kennen nur dieses Feld.
    pub category: String,
    /// Alle Kategorien (ein Theme kann zu mehreren gehören); die erste ist `category`.
    pub categories: Vec<String>,
    /// Antworten aus dem Fragebogen beim Teilen (siehe [`QUESTIONS`], [`COLORS`]), z. B.
    /// `{"anime": "Naruto", "color": "red"}`. Unbekannte Schlüssel fallen weg.
    pub details: std::collections::BTreeMap<String, String>,
    /// Größe des Vorschaubilds `[Breite, Höhe]` (leer: unbekannt), damit die Vollansicht den
    /// Platz kennt, bevor das Bild da ist.
    pub preview_size: Vec<u32>,
    /// Verkleinerte Vorschaubilder: Breite → relativer Pfad (`{"320": "previews/sized/x-320.jpg"}`).
    pub sized: std::collections::BTreeMap<String, String>,
    /// Kurze Vorschau-Animation (GIF), relativ zur Liste (leer: keine).
    pub anim: String,
    /// Eigene Version eines anderen Themes: dessen Kennung, Name und Urheber.
    pub fork_of: Option<ForkOf>,
}

/// Vorbild eines Forks in der Liste. Eigene, nachsichtige Form (unbekannte Felder werden
/// übergangen), damit neuere Listen ältere Versionen nicht stören.
#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ForkOf {
    pub id: String,
    /// Name des Vorbilds („title“ wie bei den Einträgen).
    #[serde(alias = "name")]
    pub title: String,
    pub author: String,
}

impl Entry {
    /// Gehört zur Kategorie `c`?
    pub fn in_category(&self, c: &str) -> bool {
        self.categories.iter().any(|x| x == c) || self.category == c
    }

    /// Alle Antworten auf eine Frage (mehrere möglich, siehe [`detail_values`]).
    pub fn values(&self, key: &str) -> Vec<String> {
        self.details
            .get(key)
            .map(|v| detail_values(v))
            .unwrap_or_default()
    }

    /// Haupt- und Akzentfarben zusammen (ohne doppelte).
    pub fn all_colors(&self) -> Vec<String> {
        let mut v = self.values("color");
        for c in self.values("accent") {
            if !v.contains(&c) {
                v.push(c);
            }
        }
        v
    }

    /// Hat eine Antwort auf `key`, die zu `folded` passt (schon mit [`crate::terms::key`]: gleiche
    /// Begriffsgruppe oder gleicher [`fold_key`])?
    pub fn has_value(&self, key: &str, folded: &str) -> bool {
        self.values(key)
            .iter()
            .any(|v| crate::terms::key(v) == folded)
    }

    /// Seitenverhältnis des Vorschaubilds (Breite / Höhe), falls bekannt.
    pub fn preview_aspect(&self) -> Option<f32> {
        match self.preview_size[..] {
            [w, h] if w > 0 && h > 0 => Some(w as f32 / h as f32),
            _ => None,
        }
    }

    /// Das kleinste Vorschaubild, das mindestens `need` Pixel breit ist (sonst das größte):
    /// (Breite, relativer Pfad). Breite 0 heißt: das Original. `None`: kein Vorschaubild.
    pub fn preview_for(&self, need: u32) -> Option<(u32, &str)> {
        let full = self.preview_size.first().copied().unwrap_or(0);
        let mut sized: Vec<(u32, &str)> = self
            .sized
            .iter()
            .filter_map(|(w, p)| Some((w.parse().ok()?, p.as_str())))
            .collect();
        sized.sort();
        if let Some(s) = sized.iter().find(|(w, _)| *w >= need) {
            return Some(*s);
        }
        if self.preview.is_empty() {
            return sized.last().copied();
        }
        // Das Original ist größer als jede Stufe (oder es gibt keine).
        let _ = full;
        Some((0, self.preview.as_str()))
    }
}

/// Vergleichsform für Suche und Filter: klein, ä → ae, Akzente weg, Satzzeichen werden zu
/// Leerzeichen (mehrere zusammengefasst). „Genshin-Impact“ und „genshin  impact“ werden gleich.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = true;
    for c in s.chars().flat_map(char::to_lowercase) {
        let rep: &str = match c {
            'ä' | 'æ' => "ae",
            'ö' | 'ø' | 'œ' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' => "a",
            'ç' | 'č' => "c",
            'è' | 'é' | 'ê' | 'ë' | 'ē' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ō' => "o",
            'ù' | 'ú' | 'û' | 'ū' => "u",
            'ý' | 'ÿ' => "y",
            'š' => "s",
            'ž' => "z",
            _ => "",
        };
        if !rep.is_empty() {
            out.push_str(rep);
            space = false;
        } else if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Schlüssel zum Zusammenfassen gleicher Antworten (ohne Leerzeichen): „Genshin Impact“,
/// „genshin-impact“ und „GenshinImpact“ sind eins.
pub fn fold_key(s: &str) -> String {
    fold(s).replace(' ', "")
}

/// Abstand mit vertauschten Nachbarn als einem Fehler („freiren“ → „frieren“), höchstens
/// `max + 1` (für Tippfehler in der Suche).
fn edit_distance(a: &str, b: &str, max: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 0..a.len() {
        let mut cur = vec![i + 1; b.len() + 1];
        let mut best = cur[0];
        for j in 0..b.len() {
            let mut d = (prev[j] + usize::from(a[i] != b[j]))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
            if i > 0 && j > 0 && a[i] == b[j - 1] && a[i - 1] == b[j] {
                d = d.min(before[j - 1] + 1);
            }
            cur[j + 1] = d;
            best = best.min(d);
        }
        if best > max {
            return max + 1;
        }
        before = std::mem::replace(&mut prev, cur);
    }
    prev[b.len()]
}

/// Wie gut ein Suchwort (schon mit [`fold`]) zu einem Text (schon mit [`fold`]) passt:
/// 3 ganzes Wort, 2 Wortanfang, 1 irgendwo darin oder mit kleinem Tippfehler, 0 gar nicht.
fn token_match(token: &str, text: &str) -> u32 {
    let mut best = 0;
    for word in text.split(' ') {
        if word == token {
            return 3;
        }
        if word.starts_with(token) {
            best = best.max(2);
        } else if best < 1 && token.chars().count() >= 4 {
            // Tippfehler: ein Zeichen bei kurzen, zwei bei langen Wörtern.
            let max = if token.chars().count() >= 8 { 2 } else { 1 };
            let prefix: String = word.chars().take(token.chars().count()).collect();
            if edit_distance(token, word, max) <= max || edit_distance(token, &prefix, max) <= max {
                best = 1;
            }
        }
    }
    if best == 0 && token.chars().count() >= 3 && text.contains(token) {
        best = 1;
    }
    best
}

/// Durchsuchbare Felder eines Eintrags mit Gewicht. `extra` sind übersetzte Namen (Kategorie,
/// Farbe), damit „Rot“ oder „Natur“ auch findet.
pub fn search_fields(e: &Entry, extra: &[String]) -> Vec<(String, u32)> {
    let mut v = vec![(fold(&e.title), 10), (fold(&e.author), 4)];
    v.extend(
        e.details
            .iter()
            .filter(|(k, _)| !is_color_key(k))
            .map(|(_, x)| (fold(x), 6)),
    );
    v.extend(e.tags.iter().map(|x| (fold(x), 4)));
    v.extend(extra.iter().map(|x| (fold(x), 3)));
    // Andere Sprachen und Schreibweisen derselben Sache (Begriffsgruppen).
    crate::terms::with(|t| {
        for x in e
            .details
            .values()
            .flat_map(|v| v.split(','))
            .chain(e.tags.iter().map(String::as_str))
        {
            v.extend(t.expand(x.trim()).iter().map(|w| (fold(w), 4)));
        }
    });
    v.push((fold(&e.original_author), 2));
    v.push((fold(&e.description), 1));
    v
}

/// Treffer für eine Suche: jedes Wort muss irgendwo passen. Größer ist besser; `None` passt nicht.
pub fn search_score(query: &str, fields: &[(String, u32)]) -> Option<u32> {
    let q = fold(query);
    let mut total = 0;
    for token in q.split(' ').filter(|t| !t.is_empty()) {
        let best = fields
            .iter()
            .map(|(text, w)| token_match(token, text) * w)
            .max()
            .unwrap_or(0);
        if best == 0 {
            return None;
        }
        total += best;
    }
    Some(total)
}

/// Untere Grenze des Wilson-Intervalls (95 %): „Beliebt“ ohne dass 1 Like und 0 Dislikes vor
/// 40 Likes und 3 Dislikes stehen.
pub fn wilson(up: u32, down: u32) -> f64 {
    let n = (up + down) as f64;
    if n == 0.0 {
        return 0.0;
    }
    let z = 1.96_f64;
    let p = up as f64 / n;
    (p + z * z / (2.0 * n) - z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt())
        / (1.0 + z * z / n)
}

/// Fragebogen beim Teilen: je Kategorie die Fragen (Schlüssel), alle freiwillig. Die erste Frage
/// ist der Unterfilter in „Entdecken“ (z. B. welcher Anime). Dazu kommt bei allen `color`.
pub const QUESTIONS: &[(&str, &[&str])] = &[
    ("gaming", &["game", "character"]),
    ("anime", &["anime", "character"]),
    ("scifi", &["franchise", "character"]),
    ("monitor", &["hardware"]),
    ("minimal", &["style"]),
    ("nature", &["motif"]),
    ("vehicles", &["brand", "model"]),
    ("abstract", &["style"]),
    ("film", &["franchise", "character"]),
    ("music", &["artist"]),
    ("seasonal", &["occasion"]),
    ("other", &["subject"]),
];

/// Fragen zu mehreren Kategorien, jede Frage einmal: (Kategorie, deren Text gilt, Schlüssel).
pub fn questions_for<S: AsRef<str>>(cats: &[S]) -> Vec<(&'static str, &'static str)> {
    let mut v: Vec<(&'static str, &'static str)> = Vec::new();
    for c in cats {
        let Some((cat, qs)) = QUESTIONS.iter().find(|(k, _)| *k == c.as_ref()) else {
            continue;
        };
        for q in *qs {
            if !v.iter().any(|(_, k)| k == q) {
                v.push((cat, q));
            }
        }
    }
    v
}

/// Übergeordnete Fragen zu `key` in den gewählten Kategorien: die erste Frage einer Kategorie,
/// wenn `key` dort eine spätere ist (Figur → Spiel bzw. Anime, Modell → Marke).
pub fn parent_questions<S: AsRef<str>>(cats: &[S], key: &str) -> Vec<&'static str> {
    let mut v = Vec::new();
    for c in cats {
        let qs = questions(c.as_ref());
        if let Some(first) = qs.first()
            && *first != key
            && qs.contains(&key)
            && !v.contains(first)
        {
            v.push(*first);
        }
    }
    v
}

/// Höchstens so viele Kategorien je Theme.
pub const MAX_CATEGORIES: usize = 3;

/// Kategorien eines Eintrags: die bekannten aus `cats` (ohne doppelte, höchstens
/// [`MAX_CATEGORIES`]), sonst wie [`category_of`] genau eine.
pub fn categories_of(cats: &[String], category: &str, tags: &[String], title: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for c in cats
        .iter()
        .map(String::as_str)
        .chain(std::iter::once(category))
    {
        if CATEGORIES.iter().any(|(k, _)| *k == c) && !v.iter().any(|x| x == c) {
            v.push(c.to_string());
        }
    }
    // „Sonstiges“ nur, wenn sonst nichts passt.
    if v.len() > 1 {
        v.retain(|c| c != "other");
    }
    v.truncate(MAX_CATEGORIES);
    if v.is_empty() {
        v.push(category_of("", tags, title).to_string());
    }
    v
}

#[cfg(test)]
mod color_tests {
    use super::guess_color;

    #[test]
    fn free_colour_names_get_a_colour() {
        let _g = super::tests::INDEX_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert_eq!(guess_color("Grau"), Some(0x8a8f98));
        let dark = guess_color("Dunkelblau").unwrap();
        let light = guess_color("Hellblau").unwrap();
        let blue = guess_color("blue").unwrap();
        let sum = |c: u32| (c >> 16) + ((c >> 8) & 0xff) + (c & 0xff);
        assert!(sum(dark) < sum(blue) && sum(blue) < sum(light));
        assert!(guess_color("Dunkelgrau").is_some());
        assert_eq!(guess_color("Türkis-Grün"), guess_color("grün"));
        assert_eq!(guess_color("Regenbogen"), None);
    }
}

/// Farben für den Fragebogen: Hauptfarben (Schlüssel `color`) und Akzentfarben (`accent`).
pub const COLORS: &[(&str, u32)] = &[
    ("black", 0x1e1f22),
    ("white", 0xf2f3f5),
    ("red", 0xe5484d),
    ("orange", 0xf08c2e),
    ("yellow", 0xf5d90a),
    ("green", 0x30a46c),
    ("cyan", 0x05a2c2),
    ("blue", 0x3e63dd),
    ("purple", 0x8e4ec6),
    ("pink", 0xd6409f),
    ("magenta", 0xd23ad6),
    ("brown", 0x8d5a34),
    ("gray", 0x8a8f98),
    ("gold", 0xd4a72c),
    ("silver", 0xc3c7cd),
    ("beige", 0xe3d3b0),
    ("colorful", 0),
];

/// Farbe zu einem frei eingegebenen Namen („Dunkelblau“, „light grey“, „Türkis-Grün“):
/// Grundfarbe aus dem Namen (bei mehreren die letzte, wie im Deutschen „Blaugrün“ = grün),
/// aufgehellt oder abgedunkelt nach „hell“/„dunkel“. `None`: keine Farbe erkannt.
pub fn guess_color(name: &str) -> Option<u32> {
    const BASES: &[(&str, u32)] = &[
        ("schwarz", 0x1e1f22),
        ("black", 0x1e1f22),
        ("weiss", 0xf2f3f5),
        ("white", 0xf2f3f5),
        ("rot", 0xe5484d),
        ("red", 0xe5484d),
        ("orange", 0xf08c2e),
        ("gelb", 0xf5d90a),
        ("yellow", 0xf5d90a),
        ("gruen", 0x30a46c),
        ("green", 0x30a46c),
        ("lime", 0x99d52a),
        ("mint", 0x3eb489),
        ("tuerkis", 0x05a2c2),
        ("turquoise", 0x05a2c2),
        ("cyan", 0x05a2c2),
        ("petrol", 0x1f6f78),
        ("blau", 0x3e63dd),
        ("blue", 0x3e63dd),
        ("navy", 0x1f2f6b),
        ("lila", 0x8e4ec6),
        ("violett", 0x8e4ec6),
        ("violet", 0x8e4ec6),
        ("purple", 0x8e4ec6),
        ("rosa", 0xe68fbf),
        ("pink", 0xd6409f),
        ("magenta", 0xd23ad6),
        ("braun", 0x8d5a34),
        ("brown", 0x8d5a34),
        ("grau", 0x8a8f98),
        ("grey", 0x8a8f98),
        ("gray", 0x8a8f98),
        ("gold", 0xd4a72c),
        ("silber", 0xc3c7cd),
        ("silver", 0xc3c7cd),
        ("beige", 0xe3d3b0),
    ];
    let f = fold_key(name);
    let (_, rgb) = BASES
        .iter()
        .filter_map(|(w, rgb)| f.rfind(w).map(|p| (p + w.len(), *rgb)))
        .max_by_key(|(end, _)| *end)?;
    let has = |ws: &[&str]| ws.iter().any(|w| f.contains(w));
    let mix = |to: u32, k: f32| {
        let ch = |s: u32| {
            let (a, b) = ((rgb >> s) & 0xff, (to >> s) & 0xff);
            ((a as f32) * (1.0 - k) + (b as f32) * k).round() as u32
        };
        (ch(16) << 16) | (ch(8) << 8) | ch(0)
    };
    Some(if has(&["dunkel", "dark", "deep", "tief"]) {
        mix(0x000000, 0.45)
    } else if has(&["hell", "light", "pastel", "pale", "zart"]) {
        mix(0xffffff, 0.5)
    } else {
        rgb
    })
}

/// Sprache der festen Texte in einem Theme. `none`: keine (nur Werte, Uhrzeit, Datum, Kürzel).
pub const LANGUAGE_KEY: &str = "language";
pub const LANGUAGES: &[&str] = &[
    "none", "en", "de", "ja", "zh", "ko", "ru", "es", "fr", "it", "pt", "pl", "tr", "nl",
];

/// Fragen mit Farben als Antwort: Hauptfarben (`color`) und Akzentfarben (`accent`).
pub const COLOR_KEYS: [&str; 2] = ["color", "accent"];

pub fn is_color_key(key: &str) -> bool {
    COLOR_KEYS.contains(&key)
}

/// Fragen zu einer Kategorie.
pub fn questions(category: &str) -> &'static [&'static str] {
    QUESTIONS
        .iter()
        .find(|(c, _)| *c == category)
        .map_or(&[], |(_, q)| q)
}

/// Höchstens so viele Antworten (Tags) je Frage.
pub const MAX_VALUES: usize = 6;

/// Kennzeichen eines Albums: derselbe Name vom selben Urheber, egal für welche Größe.
/// Größenwörter am Ende zählen nicht („Slate Hardware“ = „Slate Hardware Large“).
pub fn album_key(e: &Entry) -> String {
    const SIZE_WORDS: [&str; 10] = [
        "vertical",
        "horizontal",
        "portrait",
        "landscape",
        "large",
        "small",
        "compact",
        "wide",
        "hochkant",
        "quer",
    ];
    let title = e.title.to_lowercase();
    let mut words: Vec<&str> = title
        .split(|c: char| c.is_whitespace() || "()[]_-–·".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let is_size = |w: &str| {
        SIZE_WORDS.contains(&w)
            || w.split_once(['x', '×'])
                .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
    };
    while words.len() > 1 && words.last().is_some_and(|w| is_size(w)) {
        words.pop();
    }
    format!(
        "{}\n{}\n{}",
        words.join(" "),
        e.author.trim().to_lowercase(),
        e.original_author.trim().to_lowercase()
    )
}

/// Mehrere Antworten auf eine Frage stehen kommagetrennt in einem Text („Naruto, One Piece“);
/// so zeigen auch ältere Versionen sie als eine Zeile an.
pub fn detail_values(v: &str) -> Vec<String> {
    v.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// Antworten wieder zu einem Text zusammensetzen.
pub fn join_values<S: AsRef<str>>(v: &[S]) -> String {
    v.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ")
}

/// Gültiger Antwort-Schlüssel (irgendeine Frage oder `color`).
pub fn known_detail(key: &str) -> bool {
    key == LANGUAGE_KEY || is_color_key(key) || QUESTIONS.iter().any(|(_, q)| q.contains(&key))
}

/// Antworten bereinigen: nur bekannte Schlüssel, je Antwort höchstens
/// 60 Zeichen und je Frage höchstens [`MAX_VALUES`] (doppelte fallen weg), leere fallen weg.
pub fn clean_details(
    d: std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    d.into_iter()
        .filter(|(k, _)| known_detail(k))
        .map(|(k, v)| {
            let mut seen = std::collections::HashSet::new();
            let vals: Vec<String> = detail_values(&v)
                .into_iter()
                .map(|x| clip(&x, 60))
                .filter(|x| seen.insert(fold_key(x)))
                .take(MAX_VALUES)
                .collect();
            (k, join_values(&vals))
        })
        .filter(|(_, v)| !v.is_empty())
        .take(10)
        .collect()
}

/// Feste Kategorien für „Entdecken“ (Kennung, Stichwörter zum Ableiten). Reihenfolge wie in der
/// Seitenleiste; `other` fängt alles Übrige.
pub const CATEGORIES: &[(&str, &[&str])] = &[
    (
        "gaming",
        &[
            "game",
            "gaming",
            "spiel",
            "apex",
            "call of duty",
            "cod",
            "valorant",
            "fortnite",
            "minecraft",
            "league",
            "counter",
            "cs2",
            "elden",
            "gta",
            "overwatch",
            "darius",
            "metroid",
            "kirby",
            "assassin",
        ],
    ),
    (
        "anime",
        &["anime", "manga", "waifu", "chibi", "gundam", "dragon ball"],
    ),
    (
        "scifi",
        &[
            "cyberpunk",
            "sci-fi",
            "scifi",
            "science fiction",
            "neon",
            "space",
            "weltraum",
            "futur",
        ],
    ),
    (
        "film",
        &[
            "film",
            "movie",
            "serie",
            "series",
            "marvel",
            "star wars",
            "breaking bad",
            "harry potter",
            "netflix",
            "kino",
        ],
    ),
    (
        "music",
        &[
            "music", "musik", "band", "concert", "konzert", "album", "vtuber", "idol", "dj",
        ],
    ),
    (
        "seasonal",
        &[
            "christmas",
            "weihnacht",
            "xmas",
            "halloween",
            "new year",
            "neujahr",
            "silvester",
            "easter",
            "ostern",
            "advent",
        ],
    ),
    (
        "monitor",
        &[
            "monitor",
            "system",
            "hardware",
            "sensor",
            "dashboard",
            "cpu",
            "gpu",
            "stats",
        ],
    ),
    (
        "minimal",
        &["minimal", "clean", "simple", "schlicht", "einfach"],
    ),
    (
        "nature",
        &[
            "natur",
            "nature",
            "landscape",
            "landschaft",
            "forest",
            "wald",
            "ocean",
            "meer",
        ],
    ),
    (
        "vehicles",
        &[
            "car", "cars", "auto", "fahrzeug", "racing", "motorrad", "bike",
        ],
    ),
    (
        "abstract",
        &[
            "abstract", "abstrakt", "gradient", "verlauf", "pattern", "muster",
        ],
    ),
    ("other", &[]),
];

/// Kategorie eines Eintrags: die angegebene, wenn bekannt, sonst aus Stichwörtern und Titel
/// abgeleitet, sonst `other`.
pub fn category_of(category: &str, tags: &[String], title: &str) -> &'static str {
    if let Some((k, _)) = CATEGORIES.iter().find(|(k, _)| *k == category) {
        return k;
    }
    let words: Vec<String> = tags
        .iter()
        .map(|t| t.to_lowercase())
        .chain(std::iter::once(title.to_lowercase()))
        .collect();
    CATEGORIES
        .iter()
        .find(|(_, keys)| keys.iter().any(|k| words.iter().any(|w| w.contains(k))))
        .map_or("other", |(k, _)| k)
}

/// Größenklasse einer Auflösung: (kurze Seite, lange Seite). Hoch- und Querformat zählen
/// gleich, weil Themes gedreht werden. `None`, wenn keine Größe bekannt ist.
pub fn size_class(w: u32, h: u32) -> Option<(u32, u32)> {
    (w > 0 && h > 0).then(|| (w.min(h), w.max(h)))
}

/// Zollangabe in einem Modellnamen (`Smart Screen 8,8" (Rev. C)` → `8,8`), so wie sie dort
/// steht: die Zahl direkt vor dem ersten Zollzeichen.
pub fn inch_of(name: &str) -> Option<&str> {
    let end = name.find(['"', '″'])?;
    let head = &name[..end];
    let start = head
        .rfind(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .map_or(0, |i| i + 1);
    let num = head[start..].trim_matches([',', '.']);
    num.starts_with(|c: char| c.is_ascii_digit()).then_some(num)
}

/// Zollzahl zum Sortieren.
pub fn inch_value(s: &str) -> f32 {
    s.replace(',', ".").parse().unwrap_or(0.0)
}

/// Liste lesen und unbrauchbare Einträge verwerfen.
pub fn parse_index(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let idx: Index = serde_json::from_slice(bytes).map_err(|e| format!("Liste unlesbar: {e}"))?;
    if idx.format != 1 {
        return Err(format!(
            "Listenformat {} wird nicht unterstützt",
            idx.format
        ));
    }
    crate::terms::set(idx.terms);
    let mut seen = std::collections::HashSet::new();
    Ok(idx
        .themes
        .into_iter()
        .filter(|e| valid_id(&e.id) && seen.insert(e.id.clone()))
        .filter(|e| safe_rel(&e.file) && e.file.to_ascii_lowercase().ends_with(".detheme"))
        .filter(|e| e.preview.is_empty() || safe_rel(&e.preview))
        .filter(|e| e.sha256.len() == 64 && e.sha256.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|mut e| {
            e.title = clip(&e.title, 80);
            e.author = clip(&e.author, 60);
            e.description = clip(&e.description, 1000);
            e.license = clip(&e.license, 60);
            e.ported_from = clip(&e.ported_from, 100);
            e.original_author = clip(&e.original_author, 100);
            e.tags.truncate(12);
            e.tags.iter_mut().for_each(|t| *t = clip(t, 30));
            e.categories = categories_of(&e.categories, &e.category, &e.tags, &e.title);
            e.category = e.categories[0].clone();
            e.details = clean_details(std::mem::take(&mut e.details));
            if e.preview_size.len() != 2 || e.preview_size.iter().any(|x| *x == 0 || *x > 16384) {
                e.preview_size.clear();
            }
            if !(safe_rel(&e.anim) && e.anim.to_ascii_lowercase().ends_with(".gif")) {
                e.anim.clear();
            }
            e.sized.retain(|w, p| {
                w.parse::<u32>().is_ok_and(|w| (16..=8192).contains(&w)) && safe_rel(p)
            });
            e
        })
        .take(MAX_ENTRIES)
        .collect())
}

fn clip(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// Relativer Pfad ohne Ausbruch (kein `..`, kein `/` am Anfang, keine Rückstriche).
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 200
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && !p.contains('?')
        && !p.contains('#')
        && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// Adresse einer Datei neben der Liste.
pub fn url_of(rel: &str) -> String {
    let base = INDEX_URL.rsplit_once('/').map_or(INDEX_URL, |(b, _)| b);
    let enc: String = rel
        .chars()
        .map(|c| match c {
            ' ' => "%20".to_string(),
            c => c.to_string(),
        })
        .collect();
    format!("{base}/{enc}")
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 (Windows CNG).
#[cfg(windows)]
pub fn sha256(data: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0u8; 32];
    // SAFETY: Ein- und Ausgabe sind gültige Puffer; der Pseudo-Handle braucht kein Öffnen.
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    (st.0 == 0).then(|| hex(&out))
}

#[cfg(not(windows))]
pub fn sha256(_data: &[u8]) -> Option<String> {
    None
}

/// Datei per HTTPS laden (höchstens `max` Bytes). Nur Antwort 200 gilt als Erfolg.
pub fn get(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let (status, body) = request("GET", url, &[], None, max)?;
    if status != 200 {
        return Err(format!("Server antwortet mit {status}"));
    }
    Ok(body)
}

/// HTTPS-Anfrage mit Kopfzeilen und optionalem Inhalt. Gibt Status und Antwort zurück
/// (höchstens `max` Bytes). Nur `https://`.
#[cfg(windows)]
pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    max: usize,
) -> Result<(u16, Vec<u8>), String> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::PCWSTR;

    // Nur in Debug-Builds: lokaler Test-Server ohne TLS (http://127.0.0.1:<port>/…).
    let (host, path, secure, port) = if let Some(rest) = url.strip_prefix("https://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        (host, path, true, INTERNET_DEFAULT_HTTPS_PORT)
    } else if let Some(rest) = url
        .strip_prefix("http://127.0.0.1:")
        .filter(|_| cfg!(debug_assertions))
    {
        let (p, path) = rest.split_once('/').unwrap_or((rest, ""));
        let port = p
            .parse::<u16>()
            .map_err(|_| "ungültige Adresse".to_string())?;
        ("127.0.0.1", path, false, port)
    } else {
        return Err("nur HTTPS-Adressen".into());
    };
    if host.is_empty() || host.contains(['@', ':']) {
        return Err("ungültige Adresse".into());
    }
    if headers
        .iter()
        .any(|(k, v)| k.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']))
    {
        return Err("ungültige Kopfzeile".into());
    }
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let (agent, whost, wpath, wmethod) = (
        w(concat!("DisplayEngine/", env!("CARGO_PKG_VERSION"))),
        w(host),
        w(&format!("/{path}")),
        w(method),
    );
    let head: String = headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}\r\n"))
        .collect();
    let whead: Vec<u16> = head.encode_utf16().collect();
    struct H(*mut core::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Handle stammt von WinHTTP und wird genau einmal geschlossen.
                let _ = unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    // SAFETY: Alle Zeichenketten und Puffer leben bis zum Ende der Funktion; Handles werden
    // über `H` geschlossen.
    unsafe {
        let s = H(WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if s.0.is_null() {
            return Err("Internetzugang nicht verfügbar".into());
        }
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 60_000, 60_000);
        let c = H(WinHttpConnect(s.0, PCWSTR(whost.as_ptr()), port, 0));
        if c.0.is_null() {
            return Err("Server nicht erreichbar".into());
        }
        let r = H(WinHttpOpenRequest(
            c.0,
            PCWSTR(wmethod.as_ptr()),
            PCWSTR(wpath.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        ));
        if r.0.is_null() {
            return Err("Anfrage nicht möglich".into());
        }
        let total = body.map_or(0, |b| b.len()) as u32;
        WinHttpSendRequest(
            r.0,
            (!whead.is_empty()).then_some(whead.as_slice()),
            None,
            0,
            total,
            0,
        )
        .map_err(|e| e.message())?;
        // Inhalt in Stücken senden, damit große Uploads nicht an einer Zeitgrenze scheitern.
        if let Some(b) = body {
            for chunk in b.chunks(256 * 1024) {
                let mut sent = 0u32;
                WinHttpWriteData(
                    r.0,
                    Some(chunk.as_ptr() as *const _),
                    chunk.len() as u32,
                    &mut sent,
                )
                .map_err(|e| e.message())?;
            }
        }
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|e| e.message())?;
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.message())?;
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0u32;
            WinHttpReadData(r.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n)
                .map_err(|e| e.message())?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max {
                return Err("Antwort ist zu groß".into());
            }
        }
        Ok((status as u16, out))
    }
}

#[cfg(not(windows))]
pub fn request(
    _method: &str,
    _url: &str,
    _headers: &[(&str, &str)],
    _body: Option<&[u8]>,
    _max: usize,
) -> Result<(u16, Vec<u8>), String> {
    Err("nur unter Windows".into())
}

/// Für Formulare und Kopfzeilen: alles außer A–Z, a–z, 0–9 und `-_.~` als %XX (UTF-8).
pub fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    /// `parse_index` setzt die globale Begriffsliste; Tests, die es aufrufen, nacheinander.
    pub(super) static INDEX_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    use super::*;

    #[test]
    fn fold_makes_spellings_equal() {
        assert_eq!(fold("Genshin-Impact"), "genshin impact");
        assert_eq!(fold("  genshin   IMPACT!"), "genshin impact");
        assert_eq!(fold_key("Genshin Impact"), fold_key("genshin-impact"));
        assert_eq!(fold("Pokémon Größe"), "pokemon groesse");
        assert_eq!(fold("München"), fold("Muenchen"));
        assert_eq!(fold("鬼滅の刃"), "鬼滅の刃");
    }

    #[test]
    fn index_terms_let_any_language_find_and_group_answers() {
        let _g = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let json = r#"{"format":1,"themes":[],"terms":[{"id":"darkblue",
            "names":{"de":"Dunkelblau","en":"Dark blue"},"aliases":["navy"]}]}"#;
        parse_index(json.as_bytes()).unwrap();
        let e = Entry {
            title: "Neon".into(),
            details: [("color".to_string(), "Dunkelblau".to_string())].into(),
            tags: vec!["Gaming-Setup".into()],
            ..Default::default()
        };
        let f = search_fields(&e, &[]);
        assert!(search_score("dark blue", &f).is_some());
        assert!(search_score("navy", &f).is_some());
        let other = Entry {
            details: [("color".to_string(), "navy".to_string())].into(),
            ..Default::default()
        };
        let k = crate::terms::key("dark blue");
        assert!(e.has_value("color", &k) && other.has_value("color", &k));
    }

    #[test]
    fn search_needs_every_word_and_forgives_typos() {
        let e = Entry {
            title: "Neon Frieren Monitor".into(),
            author: "someone".into(),
            details: [("anime".to_string(), "Sousou no Frieren".to_string())].into(),
            description: "CPU und GPU in Rot".into(),
            ..Default::default()
        };
        let f = search_fields(&e, &["Anime".into(), "Rot".into()]);
        assert!(search_score("frieren", &f).is_some());
        assert!(search_score("anime rot", &f).is_some());
        assert!(search_score("frieren blau", &f).is_none());
        assert!(search_score("Freiren", &f).is_some(), "Tippfehler");
        assert!(search_score("monit", &f).is_some(), "Wortanfang");
        assert!(search_score("xy", &f).is_none());
        // Titel zählt mehr als Beschreibung.
        assert!(search_score("neon", &f) > search_score("gpu", &f));
        assert_eq!(search_score("", &f), Some(0));
    }

    #[test]
    fn wilson_prefers_many_votes() {
        assert!(wilson(40, 3) > wilson(1, 0));
        assert!(wilson(10, 0) > wilson(10, 5));
        assert_eq!(wilson(0, 0), 0.0);
    }

    #[test]
    fn anim_path_must_be_safe_gif() {
        let _g = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let idx = |anim: &str| {
            format!(
                r#"{{"format":1,"themes":[{{"id":"a","file":"themes/a.detheme","sha256":"{}","anim":"{anim}"}}]}}"#,
                "0".repeat(64)
            )
        };
        let one = |anim: &str| parse_index(idx(anim).as_bytes()).unwrap()[0].anim.clone();
        assert_eq!(one("previews/a.gif"), "previews/a.gif");
        assert_eq!(one("../a.gif"), "");
        assert_eq!(one("previews/a.png"), "");
    }

    #[test]
    fn preview_size_steps() {
        let e = Entry {
            preview: "previews/a.png".into(),
            preview_size: vec![1920, 480],
            sized: [
                ("320", "previews/sized/a-320.jpg"),
                ("640", "previews/sized/a-640.jpg"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into(),
            ..Default::default()
        };
        assert_eq!(e.preview_for(200), Some((320, "previews/sized/a-320.jpg")));
        assert_eq!(e.preview_for(321), Some((640, "previews/sized/a-640.jpg")));
        assert_eq!(e.preview_for(1000), Some((0, "previews/a.png")));
        assert_eq!(e.preview_aspect(), Some(4.0));
        let old = Entry {
            preview: "previews/b.png".into(),
            ..Default::default()
        };
        assert_eq!(old.preview_for(100), Some((0, "previews/b.png")));
        assert_eq!(Entry::default().preview_for(100), None);
    }

    #[test]
    fn categories_from_field_or_tags() {
        let tags = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(category_of("anime", &tags(&["cpu"]), "x"), "anime");
        assert_eq!(category_of("", &tags(&["Cyberpunk", "neon"]), "x"), "scifi");
        assert_eq!(category_of("quatsch", &[], "Apex Legends"), "gaming");
        assert_eq!(category_of("", &[], "Irgendwas"), "other");
        assert_eq!(category_of("", &tags(&["Weihnachten"]), "x"), "seasonal");
        assert_eq!(category_of("", &[], "Star Wars Hangar"), "film");
    }

    #[test]
    fn several_categories() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Bekannte in Reihenfolge, ohne doppelte und ohne „Sonstiges“ neben anderen.
        assert_eq!(
            categories_of(
                &s(&["music", "quatsch", "anime", "music", "other"]),
                "",
                &[],
                "x"
            ),
            s(&["music", "anime"])
        );
        // Alte Einträge: nur `category`.
        assert_eq!(categories_of(&[], "film", &[], "x"), s(&["film"]));
        assert_eq!(
            categories_of(&[], "", &s(&["halloween"]), "x"),
            s(&["seasonal"])
        );
        assert_eq!(
            categories_of(&s(&["a", "b"]), "", &[], "Irgendwas"),
            s(&["other"])
        );
        assert_eq!(
            categories_of(&s(&["gaming", "anime", "film", "music"]), "", &[], "x").len(),
            MAX_CATEGORIES
        );
        // Figuren hängen am Spiel bzw. Anime, die erste Frage an nichts.
        assert_eq!(
            parent_questions(&["gaming", "anime"], "character"),
            vec!["game", "anime"]
        );
        assert_eq!(parent_questions(&["anime"], "anime"), Vec::<&str>::new());
        assert_eq!(parent_questions(&["vehicles"], "model"), vec!["brand"]);
        // Fragen beider Kategorien, „Figur“ nur einmal.
        assert_eq!(
            questions_for(&["anime", "film"]),
            vec![
                ("anime", "anime"),
                ("anime", "character"),
                ("film", "franchise")
            ]
        );
        let e = Entry {
            category: "anime".into(),
            categories: s(&["anime", "music"]),
            ..Default::default()
        };
        assert!(e.in_category("music") && e.in_category("anime") && !e.in_category("film"));
    }

    #[test]
    fn album_groups_sizes_but_not_authors() {
        let e = |title: &str, author: &str| Entry {
            title: title.into(),
            author: author.into(),
            ..Default::default()
        };
        let a = album_key(&e("Slate Hardware", "x"));
        assert_eq!(a, album_key(&e("Slate Hardware Large", "X")));
        assert_eq!(a, album_key(&e("slate hardware (1920x462)", "x")));
        assert_ne!(a, album_key(&e("Slate Hardware", "y")));
        assert_ne!(
            album_key(&e("Landscape Technology", "x")),
            album_key(&e("Technology", "x"))
        );
        // Ein Größenwort allein bleibt der Name.
        assert!(album_key(&e("Large", "x")).starts_with("large\n"));
    }

    #[test]
    fn details_are_cleaned() {
        let d: std::collections::BTreeMap<String, String> = [
            ("anime", " Naruto "),
            ("color", "red"),
            ("evil", "x"),
            ("game", ""),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let c = clean_details(d);
        assert_eq!(c.len(), 2);
        assert_eq!(c["anime"], "Naruto");
        assert_eq!(c["color"], "red");
        let bad = [("evil".to_string(), "x".to_string())].into();
        assert!(clean_details(bad).is_empty());
        // Mehrere Antworten: doppelte (anders geschrieben) und falsche Farben fallen weg.
        let multi = [
            (
                "anime".to_string(),
                "Naruto, one piece ,naruto,, One-Piece, Bleach".to_string(),
            ),
            ("color".to_string(), "red, lila, blue".to_string()),
        ]
        .into();
        let c = clean_details(multi);
        assert_eq!(c["anime"], "Naruto, one piece, Bleach");
        // Farben sind freier Text wie die übrigen Antworten (bekannte als Schlüssel).
        assert_eq!(c["color"], "red, lila, blue");
        assert_eq!(detail_values(&c["anime"]).len(), 3);
        let many = [(
            "anime".to_string(),
            "a1, a2, a3, a4, a5, a6, a7, a8".to_string(),
        )]
        .into();
        assert_eq!(
            detail_values(&clean_details(many)["anime"]).len(),
            MAX_VALUES
        );
        assert_eq!(questions("anime")[0], "anime");
        assert!(questions("quatsch").is_empty());
    }

    #[test]
    fn size_classes_ignore_rotation() {
        assert_eq!(size_class(480, 1920), Some((480, 1920)));
        assert_eq!(size_class(1920, 480), Some((480, 1920)));
        assert_eq!(size_class(0, 480), None);
    }

    #[test]
    fn inches_from_model_names() {
        assert_eq!(inch_of("8,8\" USB"), Some("8,8"));
        assert_eq!(inch_of("12,68\" USB"), Some("12,68"));
        assert_eq!(inch_of("3.5\" Rev. A"), Some("3.5"));
        assert_eq!(inch_of("Smart Screen 8,8\" (Rev. C)"), Some("8,8"));
        assert_eq!(inch_of("Display FS 0,96\""), Some("0,96"));
        assert_eq!(inch_of("GrandVision 480"), None);
        assert_eq!(inch_of("480x320"), None);
        assert!(inch_value("9,2") > inch_value("8,8"));
    }

    #[test]
    fn index_rejects_unsafe_entries() {
        let _g = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let sha = "a".repeat(64);
        let json = format!(
            r#"{{"format":1,"themes":[
            {{"id":"ok","title":"Gut","file":"themes/ok.detheme","sha256":"{sha}"}},
            {{"id":"ok","title":"Doppelt","file":"themes/ok2.detheme","sha256":"{sha}"}},
            {{"id":"weg","file":"../x.detheme","sha256":"{sha}"}},
            {{"id":"exe","file":"a.exe","sha256":"{sha}"}},
            {{"id":"bad id","file":"b.detheme","sha256":"{sha}"}},
            {{"id":"nosha","file":"c.detheme","sha256":"x"}},
            {{"id":"abs","file":"/etc/c.detheme","sha256":"{sha}"}}
        ]}}"#
        );
        let v = parse_index(json.as_bytes()).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Gut");
        assert!(parse_index(br#"{"format":2,"themes":[]}"#).is_err());
        assert!(url_of("themes/a b.detheme").ends_with("/themes/a%20b.detheme"));
        assert!(url_of("x.png").starts_with("https://"));
        assert_eq!(pct("Uhr & Grün"), "Uhr%20%26%20Gr%C3%BCn");
        assert!(SHARE_URL.starts_with("https://"));
    }

    #[cfg(windows)]
    #[test]
    fn sha256_matches_known_value() {
        assert_eq!(
            sha256(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn fork_of_is_read_leniently() {
        let e: Entry = serde_json::from_str(
            r#"{"id": "neon-rot", "title": "Neon Rot",
                "fork_of": {"id": "neon", "title": "Neon", "author": "anna", "neu": 1}}"#,
        )
        .unwrap();
        let f = e.fork_of.unwrap();
        assert_eq!(
            (f.id.as_str(), f.title.as_str(), f.author.as_str()),
            ("neon", "Neon", "anna")
        );
        let e: Entry = serde_json::from_str(r#"{"id": "x"}"#).unwrap();
        assert!(e.fork_of.is_none());
    }
}
