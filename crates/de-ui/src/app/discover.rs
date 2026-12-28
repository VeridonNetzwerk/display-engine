// SPDX-License-Identifier: GPL-3.0-or-later
//! „Entdecken“: Liste aus dem Theme-Repository laden, filtern, herunterladen.

use super::feed;
use super::*;
use crate::{Dc, DcCat, DcItem};
use de_core::settings::DiscoverFilters;
use de_devices::catalog::Catalog;
use de_ui::store::{self, Entry};
use de_ui::terms;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Themes pro Seite: Kacheln und Vollansicht. Nur die Bilder der sichtbaren Seite werden geladen.
/// Zuletzt geladene Liste im Datenordner.
const INDEX_CACHE: &str = "store-index.json";

const PAGE_TILES: usize = 30;
const PAGE_FULL: usize = 8;
/// Gleichzeitige Downloads von Vorschaubildern.
const IMAGE_THREADS: usize = 4;
/// Ähnliche Themes in der rechten Spalte.
/// So viele Animationen bleiben im Speicher (nie auf der Platte).
const ANIM_CACHE: usize = 3;
/// Höchstens so viele Bilder je Animation.
const ANIM_MAX_FRAMES: usize = 120;

/// Bilder einer Vorschau-Animation mit Anzeigedauer (ms).
type AnimFrames = Rc<Vec<(Image, u32)>>;

#[derive(Default)]
pub struct State {
    entries: Vec<Entry>,
    /// Geladene Vorschaubilder (nur sichtbare Seite und gewähltes Theme): Kennung →
    /// (geladene Breite, 0 = Original; Bild). Wird nicht gespeichert.
    previews: HashMap<String, (u32, Image)>,
    /// Kennungen, deren Bild gerade geladen wird (von den Ladefäden gepflegt).
    inflight: Arc<Mutex<HashSet<String>>>,
    /// Jede neue Seite bekommt eine neue Nummer; ältere Ladefäden hören dann auf.
    image_gen: Arc<AtomicU64>,
    /// Kennungen auf der sichtbaren Seite
    page_ids: Vec<String>,
    /// Displaygröße, für die der Größenfilter zuletzt vorausgewählt wurde
    size_for: String,
    /// Reihenfolge „Für dich“: Kennung → Platz. Leer: beim nächsten Zeigen neu berechnen.
    /// So springt nichts, während man klickt und installiert.
    feed: HashMap<String, usize>,
    feed_seed: u64,
    /// Liste der sichtbaren Seite (für Bilder, die nachkommen)
    items: Option<Rc<VecModel<DcItem>>>,
    /// Bewertungen der letzten 30 Tage: Kennung → (Likes, Dislikes), für „Im Trend“
    pub(super) trend: HashMap<String, (u32, u32)>,
    /// 0 nicht geladen, 1 lädt, 2 fertig, 3 Fehler
    state: i32,
    message: String,
    downloading: HashSet<String>,
    /// Nach dem Herunterladen forken (Kennung), siehe `discover_fork`.
    fork_after: Option<String>,
    failed: HashSet<String>,
    /// Heruntergeladene Themes: Kennung → Bibliothekseintrag
    pub(super) in_library: HashMap<String, u64>,
    /// Anonyme Zahlen vom Server: Kennung → (Downloads, Favoriten)
    pub(super) stats: HashMap<String, (u32, u32)>,
    /// Bewertungen vom Server: Kennung → (Likes, Dislikes)
    pub(super) votes: HashMap<String, (u32, u32)>,
    /// Eigene Stimmen (1 Like, -1 Dislike), nur angemeldet.
    pub(super) my_votes: HashMap<String, i32>,
    pub(super) signed_in: bool,
    /// Kachel unter der Maus (leer: keine). Abgespielt wird sie, sonst das gewählte Theme.
    hover: String,
    hover_leaving: bool,
    /// Geladene Animationen (zuletzt benutzte hinten)
    anims: Vec<(String, AnimFrames)>,
    anim_loading: Option<String>,
    /// Laufende Animation
    anim_id: String,
    anim_frame: usize,
    anim_timer: Option<slint::Timer>,
}

pub(super) fn themes_dir(dir: &Path) -> PathBuf {
    dir.join("Entdecken")
}

fn size_text(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / 1_048_576.0)
    } else {
        format!("{} KB", b.div_ceil(1024))
    }
}

fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(Catalog::builtin)
}

fn fb_class(m: &Model) -> Option<(u32, u32)> {
    store::size_class(m.framebuffer.width, m.framebuffer.height)
}

/// Gemeinsame Größe für fast gleiche Auflösungen: gleiche lange Seite und höchstens 4 %
/// Unterschied an der kurzen (480×1920, 464×1920 beim 9,2″ A092 und der sichtbare Bereich des
/// 9,2″ gehören zusammen; 440×1920 vom 11,3″ nicht). Gewählt wird die größte bekannte.
fn canon(c: (u32, u32)) -> (u32, u32) {
    let near = |x: (u32, u32)| x.1 == c.1 && x.0.abs_diff(c.0) * 100 <= x.0.max(c.0) * 4;
    catalog()
        .models()
        .iter()
        .filter_map(fb_class)
        .filter(|x| near(*x))
        .max()
        .map_or(c, |x| x.max(c))
}

fn model_class(m: &Model) -> Option<(u32, u32)> {
    fb_class(m).map(canon)
}

/// Größe eines Eintrags als (Breite, Höhe): aus seiner Auflösung, sonst aus dem Display, für
/// das er gemacht ist (dann quer). `None`: für beliebige Größen. Hoch- und Querformat sind
/// verschiedene Größen.
fn class_of(e: &Entry) -> Option<(u32, u32)> {
    store::size_class(e.width, e.height)
        .or_else(|| catalog().find(&e.display).and_then(fb_class))
        .map(|c| oriented(canon(c), e.height > e.width))
}

/// (kurze, lange Seite) als (Breite, Höhe).
fn oriented((short, long): (u32, u32), portrait: bool) -> (u32, u32) {
    if portrait {
        (short, long)
    } else {
        (long, short)
    }
}

/// Größe des gewählten Displays so, wie es gerade gedreht ist.
fn display_class(model: Option<&Model>, full: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let c = model.and_then(model_class)?;
    Some(oriented(c, full.is_some_and(|(w, h)| h > w)))
}

fn class_key(c: Option<(u32, u32)>) -> String {
    c.map_or_else(|| "any".into(), |(a, b)| format!("{a}x{b}"))
}

/// Seitenverhältnis lange : kurze Seite, gängige Werte als „16:9“, „4:1“; sonst „4,36:1“.
/// Die Zollangabe sagt über die Form nichts aus, das Verhältnis schon.
fn ratio_text(c: (u32, u32)) -> String {
    let r = ratio_value(c);
    const COMMON: [(u32, u32); 14] = [
        (1, 1),
        (5, 4),
        (4, 3),
        (3, 2),
        (16, 10),
        (16, 9),
        (2, 1),
        (21, 9),
        (12, 5),
        (8, 3),
        (3, 1),
        (32, 9),
        (4, 1),
        (5, 1),
    ];
    if let Some((x, y)) = COMMON
        .iter()
        .find(|(x, y)| (r / (*x as f32 / *y as f32) - 1.0).abs() < 0.015)
    {
        return format!("{x}:{y}");
    }
    let n = format!("{r:.2}");
    if de_ui::i18n::current() == de_ui::i18n::Lang::En {
        format!("{n}:1")
    } else {
        format!("{}:1", n.replace('.', ","))
    }
}

/// Verhältnis lange : kurze Seite als Zahl (zum Sortieren).
fn ratio_value((a, b): (u32, u32)) -> f32 {
    b.max(a) as f32 / b.min(a).max(1) as f32
}

fn res_text((w, h): (u32, u32)) -> String {
    format!("{w} \u{d7} {h}")
}

/// Beschriftung einer Größenklasse: (Seitenverhältnis, Auflösung).
fn class_label(c: Option<(u32, u32)>) -> (String, String) {
    match c {
        None => (t("dc.size.any"), String::new()),
        Some(c) => (ratio_text(c), res_text(c)),
    }
}

/// Angezeigter Name einer Farbe: bekannte Schlüssel übersetzt, sonst wie eingegeben.
pub(super) fn lang_label(v: &str) -> String {
    if store::LANGUAGES.contains(&v) {
        t(&format!("lang.{v}"))
    } else {
        v.to_string()
    }
}

pub(super) fn color_label(v: &str) -> String {
    if store::COLORS.iter().any(|c| c.0 == v) {
        t(&format!("col.{v}"))
    } else {
        v.to_string()
    }
}

/// Gespeicherter Wert einer Farbe: passt sie zu einer bekannten Farbe (Schlüssel, Name oder
/// Teil davon wie „Schwarz“ in „Schwarz / dunkel“), deren Schlüssel, sonst der Text.
pub(super) fn color_key(v: &str) -> String {
    let f = store::fold_key(v);
    // Ältere Antworten und Eingaben „dunkel“/„hell“ bleiben Schwarz bzw. Weiß.
    match f.as_str() {
        "dunkel" | "dark" => return "black".into(),
        "hell" | "light" => return "white".into(),
        _ => {}
    }
    for (k, _) in store::COLORS {
        let name = t(&format!("col.{k}"));
        if f == store::fold_key(k)
            || f == store::fold_key(&name)
            || name.split('/').any(|p| store::fold_key(p) == f)
        {
            return (*k).to_string();
        }
    }
    v.trim().to_string()
}

/// Antworten aus dem Fragebogen als Zeilen („Anime: Naruto“).
fn detail_lines(e: &Entry) -> String {
    let mut keys: Vec<&str> = store::questions_for(&e.categories)
        .into_iter()
        .map(|(_, k)| k)
        .collect();
    keys.extend(store::COLOR_KEYS);
    keys.iter()
        .filter_map(|k| {
            let v = e.details.get(*k)?;
            let v = if store::is_color_key(k) {
                store::detail_values(v)
                    .iter()
                    .map(|c| color_label(c))
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                store::detail_values(v)
                    .iter()
                    .map(|x| terms::label(x))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            Some(format!("{}: {v}", t(&format!("dc.q.{k}"))))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl App {
    /// Reiter geöffnet: beim ersten Mal die Liste laden.
    fn discover_opened(&mut self) {
        if self.discover.state == 0 {
            self.discover_refresh();
        } else {
            self.push_discover();
        }
    }

    /// Liste laden, falls noch nicht geschehen (für Vorschläge beim Teilen). Bilder lädt das
    /// nicht: die kommen erst, wenn „Entdecken“ zu sehen ist.
    pub(super) fn discover_load_quietly(&mut self) {
        if self.discover.state == 0 || self.discover.state == 3 {
            self.discover_refresh();
        }
    }

    /// Alle Antworten auf eine Frage mit Anzahl (gleiche Schreibweise zusammengefasst, die
    /// häufigste Schreibweise gewinnt).
    /// Likes aller Themes mit dieser Antwort (wie bei Medal neben der Anzahl), je `fold_key`
    /// der angezeigten Schreibweise (Farben übersetzt).
    /// Themes einer Kategorie und deren Likes zusammen.
    pub(super) fn discover_category_stats(&self, cat: &str) -> (usize, u32) {
        let mut out = (0, 0);
        for e in self.discover.entries.iter().filter(|e| e.in_category(cat)) {
            out.0 += 1;
            out.1 += self.discover.votes.get(&e.id).map_or(0, |v| v.0);
        }
        out
    }

    /// Likes je Antwort auf `key`, nur aus Themes, für die `keep` gilt.
    pub(super) fn discover_likes(
        &self,
        key: &str,
        keep: &dyn Fn(&Entry) -> bool,
    ) -> HashMap<String, u32> {
        let mut out: HashMap<String, u32> = HashMap::new();
        for e in self.discover.entries.iter().filter(|e| keep(e)) {
            let likes = self.discover.votes.get(&e.id).map(|v| v.0).unwrap_or(0);
            for v in e.values(key) {
                let v = if store::is_color_key(key) {
                    color_label(&v)
                } else {
                    v.to_string()
                };
                *out.entry(terms::key(&v)).or_default() += likes;
            }
        }
        out
    }

    /// Antworten auf `key` mit Anzahl Themes, nur aus Themes, für die `keep` gilt.
    pub(super) fn discover_answers(
        &self,
        key: &str,
        keep: &dyn Fn(&Entry) -> bool,
    ) -> Vec<(String, usize)> {
        let mut by: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for e in self.discover.entries.iter().filter(|e| keep(e)) {
            for v in e.values(key) {
                *by.entry(terms::key(&v)).or_default().entry(v).or_default() += 1;
            }
        }
        by.into_values()
            .map(|spellings| {
                let n = spellings.values().sum();
                let best = spellings
                    .into_iter()
                    .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
                    .map(|x| x.0)
                    .unwrap_or_default();
                (terms::label(&best), n)
            })
            .collect()
    }

    /// Reihenfolge „Für dich“ aus dem, was man installiert, gemerkt und bewertet hat.
    fn build_feed(&self, fits: &dyn Fn(&Entry) -> bool) -> HashMap<String, usize> {
        let d = &self.discover;
        feed::rank(
            &d.entries,
            |e| {
                let installed = d.in_library.contains_key(&e.id);
                let kept = self
                    .settings
                    .collections
                    .iter()
                    .any(|l| l.ids.contains(&e.id));
                let vote = d.my_votes.get(&e.id).copied().unwrap_or(0);
                let (up, down) = d.votes.get(&e.id).copied().unwrap_or((0, 0));
                let mut taste = f32::from(u8::from(installed)) * 2.0;
                taste += f32::from(u8::from(kept)) * 3.0;
                if vote > 0 {
                    taste += 3.0;
                } else if vote < 0 {
                    taste = -3.0;
                }
                feed::Signals {
                    taste,
                    installed,
                    fits: fits(e),
                    up,
                    down,
                    downloads: d.stats.get(&e.id).map_or(0, |s| u64::from(s.0)),
                }
            },
            d.feed_seed,
        )
    }

    fn discover_refresh(&mut self) {
        if self.discover.state == 1 {
            return;
        }
        self.discover.state = 1;
        self.discover.message = store::INDEX_URL.to_string();
        self.push_discover();
        let cache = self.dir.as_ref().map(|d| d.join(INDEX_CACHE));
        std::thread::spawn(move || {
            let r = store::get(store::INDEX_URL, store::MAX_INDEX).and_then(|b| {
                let v = store::parse_index(&b)?;
                // Für den nächsten Start: Namen und Autoren der Bibliothek ohne Netz.
                if let Some(p) = cache {
                    let _ = std::fs::write(p, &b);
                }
                Ok(v)
            });
            post(move |a| a.discover_loaded(r));
        });
    }

    /// Beim Start: die zuletzt geladene Liste, damit heruntergeladene Themes in der
    /// Bibliothek Namen, Autor und Bewertung behalten.
    pub fn discover_restore(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if let Some(v) = std::fs::read(dir.join(INDEX_CACHE))
            .ok()
            .and_then(|b| store::parse_index(&b).ok())
        {
            self.discover.entries = v;
            self.discover_scan_library();
        }
        let themes = themes_dir(&dir);
        if self
            .library
            .items
            .iter()
            .any(|i| i.path.starts_with(&themes))
        {
            self.discover_refresh();
        }
    }

    /// Name eines Bibliothekseintrags: bei Themes aus „Entdecken“ deren Titel.
    pub(super) fn shown_title(&self, i: &de_core::library::Item) -> String {
        self.discover_id_of(i.id)
            .and_then(|id| self.discover.entries.iter().find(|e| e.id == id))
            .map_or_else(|| i.title(), |e| e.title.clone())
    }

    /// Eintrag der Liste zu einem Bibliothekseintrag aus „Entdecken“.
    pub(super) fn discover_entry_of(&self, lib: u64) -> Option<&Entry> {
        let id = self.discover_id_of(lib)?;
        self.discover.entries.iter().find(|e| e.id == id)
    }

    /// Autor eines Bibliothekseintrags aus „Entdecken“ (sonst leer).
    pub(super) fn discover_author(&self, lib: u64) -> String {
        self.discover_id_of(lib)
            .and_then(|id| self.discover.entries.iter().find(|e| e.id == id))
            .map_or_else(String::new, |e| e.author.clone())
    }

    /// Autor und Bewertung des gewählten Bibliothekseintrags.
    pub(super) fn push_library_meta(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Dc>();
        let e = self
            .selected
            .and_then(|lib| self.discover_id_of(lib))
            .and_then(|id| self.discover.entries.iter().find(|e| e.id == id));
        let Some(e) = e else {
            g.set_lib_id("".into());
            return;
        };
        let (up, down) = self.discover.votes.get(&e.id).copied().unwrap_or((0, 0));
        g.set_lib_id(e.id.clone().into());
        g.set_lib_by(format!("{} {}", t("dc.by"), e.author).into());
        g.set_lib_up(up as i32);
        g.set_lib_down(down as i32);
        g.set_lib_vote(self.discover.my_votes.get(&e.id).copied().unwrap_or(0));
    }

    fn discover_loaded(&mut self, r: Result<Vec<Entry>, String>) {
        match r {
            Ok(v) => {
                self.discover.state = 2;
                // Neu geladen (auch über den Knopf): neu mischen.
                self.discover.feed.clear();
                self.discover.feed_seed = self.discover.feed_seed.wrapping_add(2);
                self.discover.message.clear();
                self.discover.entries = v;
                self.discover_scan_library();
                self.rebuild_tiles();
                self.push_selection();
                self.votes_reload();
            }
            Err(e) => {
                self.discover.state = 3;
                self.discover.message = e;
            }
        }
        self.push_discover();
    }

    /// Benötigte Bildbreite in Pixeln: Kachel und rechte Spalte (etwa 300 px) oder in der
    /// Vollansicht die Breite der Liste.
    /// Benötigte Bildbreite für einen Eintrag: Vollansicht so breit wie die Liste; Kachel füllt
    /// ein Quadrat (breite Bilder brauchen also Kante × Seitenverhältnis), mindestens die rechte
    /// Spalte (etwa 300 px).
    fn discover_need_px(&self, full: bool, aspect: Option<f32>) -> u32 {
        let Some(w) = &self.window else { return 640 };
        let s = w.window().scale_factor().max(0.5);
        if full {
            let win = w.window().size().width as f32;
            (win - 560.0 * s).max(320.0) as u32
        } else {
            let tile = w.global::<crate::Vw>().get_tile().max(90.0);
            let a = aspect.unwrap_or(4.0).max(1.0);
            ((tile * a).clamp(300.0, 2400.0) * s) as u32
        }
    }

    /// Kachelgröße geändert: Bilder in passender Schärfe nachladen.
    pub(super) fn discover_tile_resized(&mut self) {
        if self.discover.state == 2 {
            self.discover_images();
        }
    }

    /// Bilder der sichtbaren Seite (und des gewählten Themes) laden, andere vergessen.
    fn discover_images(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Dc>();
        let selected = g.get_selected().to_string();
        let mut wanted: Vec<String> = self.discover.page_ids.clone();
        if !selected.is_empty() && !wanted.contains(&selected) {
            wanted.push(selected);
        }
        self.discover
            .previews
            .retain(|id, _| wanted.iter().any(|w| w == id));
        // Nur laden, solange „Entdecken“ zu sehen ist.
        if w.get_tab() != 1 {
            return;
        }
        let full = g.get_full_view();
        let inflight = self
            .discover
            .inflight
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let jobs: Vec<(String, u32, String)> = wanted
            .iter()
            .filter(|id| !inflight.contains(*id))
            .filter_map(|id| {
                let e = self.discover.entries.iter().find(|e| &e.id == id)?;
                let (step, rel) = e.preview_for(self.discover_need_px(full, e.preview_aspect()))?;
                // Schon da in dieser Größe oder größer (Original zählt als größte).
                match self.discover.previews.get(id) {
                    Some((have, _)) if *have == 0 || (step != 0 && *have >= step) => None,
                    _ => Some((id.clone(), step, store::url_of(rel))),
                }
            })
            .collect();
        let generation = self.discover.image_gen.fetch_add(1, Ordering::SeqCst) + 1;
        if jobs.is_empty() {
            return;
        }
        // Von hinten abgeholt: umdrehen, damit die Seite von oben nach unten lädt.
        let mut jobs = jobs;
        jobs.reverse();
        let queue = Arc::new(Mutex::new(jobs));
        for _ in 0..IMAGE_THREADS {
            let (queue, inflight, current) = (
                queue.clone(),
                self.discover.inflight.clone(),
                self.discover.image_gen.clone(),
            );
            std::thread::spawn(move || {
                loop {
                    // Neue Seite gewählt: Rest dieser Seite nicht mehr laden.
                    if current.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    let Some((id, step, url)) = queue.lock().ok().and_then(|mut q| q.pop()) else {
                        return;
                    };
                    if let Ok(mut f) = inflight.lock() {
                        f.insert(id.clone());
                    }
                    let img = store::get(&url, store::MAX_PREVIEW)
                        .ok()
                        .and_then(|b| image::load_from_memory(&b).ok())
                        .map(|img| {
                            // Sehr große Originale verkleinern.
                            let max = de_theme::package::PREVIEW_MAX;
                            if img.width().max(img.height()) > max {
                                img.thumbnail(max, max)
                            } else {
                                img
                            }
                            .to_rgba8()
                        });
                    if let Ok(mut f) = inflight.lock() {
                        f.remove(&id);
                    }
                    if let Some(img) = img {
                        post(move |a| a.discover_image(id, step, img));
                    }
                }
            });
        }
    }

    /// Ein Bild ist da: nur die eine Kachel (und die rechte Spalte) neu zeichnen.
    fn discover_image(&mut self, id: String, step: u32, img: image::RgbaImage) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Dc>();
        let selected = g.get_selected().to_string();
        if !self.discover.page_ids.contains(&id) && selected != id {
            return;
        }
        let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            img.as_raw(),
            img.width(),
            img.height(),
        );
        let image = Image::from_rgba8(buf);
        let aspect = img.width() as f32 / img.height().max(1) as f32;
        self.discover
            .previews
            .insert(id.clone(), (step, image.clone()));
        let set = |it: &mut DcItem| {
            it.preview = image.clone();
            it.has_preview = true;
            it.aspect = aspect;
        };
        if let Some(m) = &self.discover.items
            && let Some(i) = (0..m.row_count()).find(|i| m.row_data(*i).is_some_and(|r| r.id == id))
            && let Some(mut r) = m.row_data(i)
        {
            set(&mut r);
            m.set_row_data(i, r);
        }
        if selected == id && g.get_has_current() {
            let mut c = g.get_current();
            set(&mut c);
            g.set_current(c);
        }
    }

    /// Schon heruntergeladene Themes in der Bibliothek finden.
    fn discover_scan_library(&mut self) {
        let Some(dir) = self.dir.as_ref().map(|d| themes_dir(d)) else {
            return;
        };
        self.discover.in_library.clear();
        for e in &self.discover.entries {
            let p = dir.join(format!("{}.detheme", e.id));
            if let Some(id) = self
                .library
                .items
                .iter()
                .find(|i| i.path == p)
                .map(|i| i.id)
            {
                self.discover.in_library.insert(e.id.clone(), id);
            }
        }
    }

    fn discover_download(&mut self, id: String) {
        let Some(e) = self.discover.entries.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        let Some(dir) = self.dir.as_ref().map(|d| themes_dir(d)) else {
            return;
        };
        if !self.discover.downloading.insert(id.clone()) {
            return;
        }
        self.discover.failed.remove(&id);
        self.push_discover();
        std::thread::spawn(move || {
            let r = (|| -> Result<PathBuf, String> {
                let bytes = store::get(&store::url_of(&e.file), store::MAX_THEME)?;
                if store::sha256(&bytes).as_deref() != Some(e.sha256.to_ascii_lowercase().as_str())
                {
                    return Err("Prüfsumme stimmt nicht".into());
                }
                std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
                let tmp = dir.join(format!("{}.part", e.id));
                std::fs::write(&tmp, &bytes).map_err(|x| x.to_string())?;
                // Wie jede andere Theme-Datei prüfen, bevor sie in die Bibliothek kommt.
                if let Err(x) = de_theme::Package::load(&tmp) {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(x.to_string());
                }
                let fin = dir.join(format!("{}.detheme", e.id));
                std::fs::rename(&tmp, &fin).map_err(|x| x.to_string())?;
                Ok(fin)
            })();
            post(move |a| a.discover_done(id, r));
        });
    }

    /// Eigene Version eines Themes aus „Entdecken“ anlegen (vorher herunterladen, falls nötig).
    fn discover_fork(&mut self, id: String) {
        if let Some(path) = self.discover_installed_path(&id) {
            let parent = self.discover_entry(&id).map(|e| de_theme::model::ForkOf {
                id: e.id,
                name: e.title,
                author: e.author,
            });
            self.fork_path(&path, parent);
        } else {
            self.discover.fork_after = Some(id.clone());
            self.discover_download(id);
        }
    }

    /// Kennung in „Entdecken“ eines heruntergeladenen Bibliothekseintrags.
    pub(super) fn discover_id_of(&self, lib: u64) -> Option<String> {
        self.discover
            .in_library
            .iter()
            .find(|(_, l)| **l == lib)
            .map(|(id, _)| id.clone())
    }

    fn discover_done(&mut self, id: String, r: Result<PathBuf, String>) {
        self.discover.downloading.remove(&id);
        let fork = self.discover.fork_after.as_deref() == Some(id.as_str());
        if fork {
            self.discover.fork_after = None;
        }
        match r {
            Ok(path) if fork => {
                self.discover_done(id.clone(), Ok(path));
                self.discover_fork(id);
                return;
            }
            Ok(path) => {
                self.theme_meta.borrow_mut().clear();
                let lib_id = self
                    .library
                    .items
                    .iter()
                    .find(|i| i.path == path)
                    .map(|i| i.id)
                    .or_else(|| self.library.add(&path));
                if let Some(lib_id) = lib_id {
                    self.stats_send(&id, "download");
                    self.discover.in_library.insert(id.clone(), lib_id);
                    self.schedule_save();
                    // Vorschaubild erzeugen, sonst bleibt die Kachel leer.
                    if let Some(i) = self.library.get(lib_id) {
                        let _ = self.thumbs_tx.send(self.thumb_job(i));
                    }
                    self.rebuild_tiles();
                    let title = self
                        .discover
                        .entries
                        .iter()
                        .find(|e| e.id == id)
                        .map(|e| e.title.clone())
                        .unwrap_or_default();
                    self.show_toast(tf("dc.done", &[("0", &title)]));
                }
            }
            Err(e) => {
                self.discover.failed.insert(id);
                self.discover.message = e;
            }
        }
        self.push_discover();
    }

    /// Installiertes Theme entfernen: aus der Bibliothek nehmen und die heruntergeladene
    /// Kopie löschen (nur die eigene Datei `<Themes>/<id>.detheme`).
    fn discover_remove(&mut self, id: String) {
        let Some(lib) = self.discover.in_library.remove(&id) else {
            return;
        };
        let path = self.library.get(lib).map(|i| i.path.clone());
        let own = self
            .dir
            .as_ref()
            .map(|d| themes_dir(d).join(format!("{id}.detheme")));
        self.remove_item(lib);
        if let (Some(p), Some(own)) = (path, own)
            && p == own
        {
            let _ = std::fs::remove_file(&p);
        }
        self.theme_meta.borrow_mut().clear();
        let title = self
            .discover
            .entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.title.clone())
            .unwrap_or_default();
        self.show_toast(tf("dc.removed", &[("0", &title)]));
        self.push_discover();
    }

    // ------------------------------------------------------------ Vorschau-Animation

    /// Maus über einer Kachel (`on`) oder weg. Weg erst kurz später, damit der Wechsel zwischen
    /// Kachel und Knopf darauf nicht flackert.
    fn discover_hover(&mut self, id: String, on: bool) {
        self.tile_hover(format!("dc:{id}"), on);
        if on {
            self.discover.hover = id;
            self.discover.hover_leaving = false;
            self.discover_anim_update();
        } else if self.discover.hover == id {
            self.discover.hover_leaving = true;
            slint::Timer::single_shot(std::time::Duration::from_millis(80), move || {
                with_app(|a| {
                    if a.discover.hover_leaving && a.discover.hover == id {
                        a.discover.hover.clear();
                        a.discover.hover_leaving = false;
                        a.discover_anim_update();
                    }
                });
            });
        }
    }

    /// Welche Animation laufen soll: Kachel unter der Maus, sonst das gewählte Theme. Es läuft
    /// immer höchstens eine.
    fn discover_anim_update(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Dc>();
        let target = if w.get_tab() != 1 {
            String::new()
        } else if !self.discover.hover.is_empty() {
            self.discover.hover.clone()
        } else {
            g.get_selected().to_string()
        };
        let anim = self
            .discover
            .entries
            .iter()
            .find(|e| e.id == target)
            .map(|e| e.anim.clone())
            .filter(|a| !a.is_empty());
        let Some(rel) = anim else {
            self.discover_anim_stop();
            return;
        };
        if self.discover.anim_id == target {
            return;
        }
        if let Some(i) = self.discover.anims.iter().position(|(id, _)| *id == target) {
            let hit = self.discover.anims.remove(i);
            let frames = hit.1.clone();
            self.discover.anims.push(hit);
            self.discover_anim_start(target, frames);
            return;
        }
        // Erst laden; bis dahin zeigt die Kachel das Standbild.
        self.discover_anim_stop();
        if self.discover.anim_loading.as_deref() == Some(target.as_str()) {
            return;
        }
        self.discover.anim_loading = Some(target.clone());
        let url = store::url_of(&rel);
        std::thread::spawn(move || {
            let frames = store::get(&url, store::MAX_ANIM)
                .ok()
                .and_then(|b| decode_gif(&b));
            post(move |a| a.discover_anim_loaded(target, frames));
        });
    }

    fn discover_anim_loaded(
        &mut self,
        id: String,
        frames: Option<Vec<(SharedPixelBuffer<Rgba8Pixel>, u32)>>,
    ) {
        if self.discover.anim_loading.as_deref() == Some(id.as_str()) {
            self.discover.anim_loading = None;
        }
        let Some(frames) = frames else { return };
        let frames: AnimFrames = Rc::new(
            frames
                .into_iter()
                .map(|(b, d)| (Image::from_rgba8(b), d))
                .collect(),
        );
        self.discover.anims.retain(|(k, _)| *k != id);
        self.discover.anims.push((id, frames));
        while self.discover.anims.len() > ANIM_CACHE {
            self.discover.anims.remove(0);
        }
        self.discover_anim_update();
    }

    fn discover_anim_start(&mut self, id: String, frames: AnimFrames) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Dc>();
        let Some((first, delay)) = frames.first().cloned() else {
            return;
        };
        g.set_anim_frame(first);
        g.set_anim_id(id.clone().into());
        self.discover.anim_id = id;
        self.discover.anim_frame = 0;
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(delay.clamp(30, 1000) as u64),
            || {
                with_app(|a| a.discover_anim_tick());
            },
        );
        self.discover.anim_timer = Some(timer);
    }

    fn discover_anim_tick(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        // Reiter gewechselt: anhalten.
        if w.get_tab() != 1 {
            self.discover_anim_stop();
            return;
        }
        let Some(frames) = self
            .discover
            .anims
            .iter()
            .find(|(k, _)| *k == self.discover.anim_id)
            .map(|(_, f)| f.clone())
        else {
            self.discover_anim_stop();
            return;
        };
        self.discover.anim_frame = (self.discover.anim_frame + 1) % frames.len().max(1);
        if let Some((img, _)) = frames.get(self.discover.anim_frame) {
            w.global::<Dc>().set_anim_frame(img.clone());
        }
    }

    fn discover_anim_stop(&mut self) {
        self.discover.anim_timer = None;
        if !self.discover.anim_id.is_empty() {
            self.discover.anim_id.clear();
            if let Some(w) = &self.window {
                w.global::<Dc>().set_anim_id("".into());
            }
        }
    }

    /// Eintrag der Theme-Liste (Kopie).
    pub(super) fn discover_entry(&self, id: &str) -> Option<Entry> {
        self.discover.entries.iter().find(|e| e.id == id).cloned()
    }

    /// Datei eines installierten Themes, falls vorhanden.
    pub(super) fn discover_installed_path(&self, id: &str) -> Option<PathBuf> {
        let lib = *self.discover.in_library.get(id)?;
        self.library
            .get(lib)
            .map(|i| i.path.clone())
            .filter(|p| p.exists())
    }

    fn discover_show(&mut self, id: String) {
        if let Some(lib) = self.discover.in_library.get(&id).copied() {
            if let Some(w) = &self.window {
                w.set_tab(0);
            }
            self.select_tile(lib);
        }
    }

    /// Ein Eintrag für die Oberfläche.
    fn dc_item(&self, e: &Entry, fits: bool) -> DcItem {
        let state = if self.discover.downloading.contains(&e.id) {
            1
        } else if self.discover.in_library.contains_key(&e.id) {
            2
        } else if self.discover.failed.contains(&e.id) {
            3
        } else {
            0
        };
        let preview = self.discover.previews.get(&e.id).map(|p| p.1.clone());
        let votes = self.discover.votes.get(&e.id).copied().unwrap_or((0, 0));
        let stats = self.discover.stats.get(&e.id).copied().unwrap_or((0, 0));
        DcItem {
            id: e.id.clone().into(),
            title: e.title.clone().into(),
            author: e.author.clone().into(),
            byline: byline(e).into(),
            description: e.description.clone().into(),
            tags: e
                .tags
                .iter()
                .map(|x| terms::label(x))
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
            category: e
                .categories
                .iter()
                .map(|c| t(&format!("dc.cat.{c}")))
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
            display: match (catalog().find(&e.display), class_of(e)) {
                (Some(m), Some(c)) => format!("{} {} ({})", m.vendor, m.name, res_text(c)),
                (Some(m), None) => format!("{} {}", m.vendor, m.name),
                (None, Some(c)) => res_text(c),
                (None, None) => t("ed.display.any"),
            }
            .into(),
            screen_short: class_label(class_of(e)).0.into(),
            screen: {
                let (l, sub) = class_label(class_of(e));
                if sub.is_empty() {
                    l
                } else {
                    format!("{l} \u{b7} {sub}")
                }
            }
            .into(),
            size: size_text(e.size).into(),
            license: e.license.clone().into(),
            fork: e
                .fork_of
                .as_ref()
                .map(|f| {
                    if f.author.is_empty() {
                        f.title.clone()
                    } else {
                        format!("{} · {}", f.title, f.author)
                    }
                })
                .unwrap_or_default()
                .into(),
            ported: if e.ported_from.is_empty() {
                String::new()
            } else {
                format!("{} · {}", e.ported_from, e.original_author)
            }
            .into(),
            has_preview: preview.is_some(),
            // Seitenverhältnis aus der Liste, damit die Vollansicht nicht springt.
            aspect: preview
                .as_ref()
                .map(|p| {
                    let s = p.size();
                    s.width as f32 / s.height.max(1) as f32
                })
                .or_else(|| e.preview_aspect())
                .unwrap_or(4.0),
            preview: preview.unwrap_or_default(),
            fits,
            state,
            details: detail_lines(e).into(),
            up: votes.0 as i32,
            down: votes.1 as i32,
            my_vote: self.discover.my_votes.get(&e.id).copied().unwrap_or(0),
            album: Default::default(),
            downloads: stats.0 as i32,
            favs: stats.1 as i32,
        }
    }

    /// Gespeicherte Filter in die Oberfläche (beim Öffnen des Fensters). Beim allerersten Mal
    /// zeigt „Entdecken“ die Größe des eigenen Displays.
    pub(super) fn discover_restore_filters(&self, w: &AppWindow) {
        let g = w.global::<Dc>();
        if let Some(f) = &self.settings.discover_filters {
            g.set_category(f.category.clone().into());
            g.set_sub(f.sub.clone().into());
            g.set_size(f.size.clone().into());
            g.set_color(f.color.clone().into());
            g.set_lang(f.language.clone().into());
            g.set_orient(f.orientation.clone().into());
            g.set_sort(f.sort.clamp(0, 6));
            g.set_hide_installed(f.hide_installed);
        }
    }

    /// Filter geändert: zur ersten Seite, Filter merken, neu zeigen.
    fn discover_filter_changed(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Dc>();
        g.set_page(0);
        let f = DiscoverFilters {
            category: g.get_category().into(),
            sub: g.get_sub().into(),
            size: g.get_size().into(),
            color: g.get_color().into(),
            language: g.get_lang().into(),
            orientation: g.get_orient().into(),
            sort: g.get_sort(),
            hide_installed: g.get_hide_installed(),
        };
        let full = g.get_full_view();
        if self.settings.discover_filters.as_ref() != Some(&f)
            || self.settings.discover_full_view != full
        {
            self.settings.discover_filters = Some(f);
            self.settings.discover_full_view = full;
            self.schedule_save();
        }
        self.push_discover();
    }

    fn discover_chip_remove(&mut self, kind: &str) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Dc>();
        match kind {
            "query" => g.set_query("".into()),
            "cat" => {
                g.set_category("".into());
                g.set_sub("".into());
            }
            "sub" => g.set_sub("".into()),
            "size" => g.set_size("".into()),
            "color" => g.set_color("".into()),
            "lang" => g.set_lang("".into()),
            "orient" => g.set_orient("".into()),
            "author" => g.set_author("".into()),
            "list" => g.set_list("".into()),
            "installed" => g.set_hide_installed(false),
            _ => {}
        }
        self.discover_filter_changed();
    }

    fn discover_reset(&mut self) {
        for k in [
            "query",
            "cat",
            "size",
            "color",
            "lang",
            "orient",
            "author",
            "installed",
            "list",
        ] {
            self.discover_chip_remove(k);
        }
    }

    pub(super) fn push_discover(&mut self) {
        let Some(w) = self.window.as_ref().map(|w| w.clone_strong()) else {
            return;
        };
        let g = w.global::<Dc>();
        let query = g.get_query().trim().to_string();
        let author = g.get_author().to_string();
        let hide_installed = g.get_hide_installed();
        let model = self.current_model();
        let full = self.full_size();
        // Die Größe des gewählten Displays ist vorausgewählt; eine eigene Wahl bleibt, bis
        // ein anderes Display (oder eine andere Drehung) gewählt wird.
        let mine = display_class(model.as_ref(), full);
        let mine_key = mine.map(|c| class_key(Some(c)));
        if let Some(k) = mine_key.clone()
            && k != self.discover.size_for
            && !self.discover.entries.is_empty()
        {
            let any = self
                .discover
                .entries
                .iter()
                .any(|e| class_key(class_of(e)) == k);
            // Eine gewählte Ausrichtung, zu der das Display nicht passt, bleibt bestehen.
            let orient = g.get_orient();
            let fits_orient =
                orient.is_empty() || mine.is_some_and(|(w, h)| (h > w) == (orient == "portrait"));
            g.set_size(if any && fits_orient { k.as_str() } else { "" }.into());
            g.set_page(0);
            self.discover.size_for = k;
            self.discover.feed.clear();
        }
        let fits = |e: &Entry| -> bool {
            match (&model, full) {
                (Some(m), _) if !e.display.is_empty() && e.display == m.id => true,
                // gleiche Größenklasse (z. B. 8,8" und 9,2")
                (Some(_), _) if class_of(e).is_some() && class_of(e) == mine => true,
                (_, Some((fw, fh))) if e.width > 0 && e.height > 0 => {
                    // gleiches Seitenverhältnis (auf 2 % genau)
                    let a = e.width as f32 / e.height as f32;
                    let b = fw as f32 / fh as f32;
                    (a / b - 1.0).abs() < 0.02
                }
                (None, _) => true,
                _ => e.display.is_empty() && e.width == 0,
            }
        };
        // Favoriten oder eigene Sammlung
        let list = g.get_list().to_string();
        let list_ids: Option<HashSet<&str>> = match list.as_str() {
            "" => None,
            k => Some(
                super::lists::list_index(k)
                    .and_then(|i| self.settings.collections.get(i))
                    .map(|l| l.ids.iter().map(String::as_str).collect())
                    .unwrap_or_default(),
            ),
        };
        // Suche: jedes Wort muss passen; Treffer im Titel zählen mehr.
        let mut scores: HashMap<&str, u32> = HashMap::new();
        let mut base: Vec<&Entry> = self
            .discover
            .entries
            .iter()
            .filter(|e| author.is_empty() || e.author == author)
            .filter(|e| list_ids.as_ref().is_none_or(|l| l.contains(e.id.as_str())))
            .filter(|e| !(hide_installed && self.discover.in_library.contains_key(&e.id)))
            .filter(|e| {
                if query.is_empty() {
                    return true;
                }
                let mut extra: Vec<String> = e
                    .categories
                    .iter()
                    .map(|c| t(&format!("dc.cat.{c}")))
                    .collect();
                for c in e.all_colors() {
                    extra.push(color_label(&c));
                }
                match store::search_score(&query, &store::search_fields(e, &extra)) {
                    Some(s) => {
                        scores.insert(e.id.as_str(), s);
                        true
                    }
                    None => false,
                }
            })
            .collect();
        // Seitenleiste wie in Wallpaper Engine: jede Gruppe zählt mit den übrigen Filtern.
        let cat = g.get_category().to_string();
        let size = g.get_size().to_string();
        let sub = g.get_sub().to_string();
        let color = g.get_color().to_string();
        let keys: HashMap<&str, String> = base
            .iter()
            .map(|e| (e.id.as_str(), class_key(class_of(e))))
            .collect();
        // Themes für beliebige Größen passen in jede Größe.
        let in_size = |e: &Entry, s: &str| -> bool {
            let k = keys[e.id.as_str()].as_str();
            s.is_empty() || k == s || (k == "any" && s != "any")
        };
        let in_cat = |e: &Entry| cat.is_empty() || e.in_category(&cat);
        // Unterfilter: erste Frage der Kategorie (z. B. welcher Anime); gleiche Antworten in
        // anderer Schreibweise („Genshin-Impact“, „genshin impact“) zählen zusammen.
        let sub_key = store::questions(&cat).first().copied().unwrap_or("");
        // Mehrere Antworten: das Theme zählt bei jeder (z. B. zwei Animes).
        let subs_of = |e: &Entry| -> Vec<(String, String)> {
            let mut v: Vec<(String, String)> = e
                .values(sub_key)
                .into_iter()
                .map(|x| (terms::key(&x), terms::label(&x)))
                .filter(|(k, _)| !k.is_empty())
                .collect();
            v.dedup_by(|a, b| a.0 == b.0);
            v
        };
        let in_sub = |e: &Entry| sub.is_empty() || e.has_value(sub_key, &sub);
        // Haupt- oder Akzentfarbe: wer „Rot“ sucht, will auch rote Akzente sehen.
        let lang = g.get_lang().to_string();
        let in_lang = |e: &Entry| lang.is_empty() || e.has_value(store::LANGUAGE_KEY, &lang);
        let in_tone = |e: &Entry| {
            color.is_empty() || e.has_value("color", &color) || e.has_value("accent", &color)
        };
        let in_color = |e: &Entry| in_tone(e) && in_lang(e);

        // Ausrichtung gilt für alles Weitere; ihre eigenen Zahlen zählen ohne das Format,
        // denn ein Format hat schon eine Ausrichtung. Themes für jede Größe passen immer.
        let orient = g.get_orient().to_string();
        let turned = |e: &Entry, o: &str| {
            o.is_empty() || class_of(e).is_none_or(|(w, h)| (h > w) == (o == "portrait"))
        };
        let for_orient: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| in_cat(e) && in_sub(e) && in_color(e))
            .collect();
        let orients: Vec<DcCat> = [
            ("", "dc.orient.all"),
            ("landscape", "dc.orient.landscape"),
            ("portrait", "dc.orient.portrait"),
        ]
        .into_iter()
        .map(|(k, label)| DcCat {
            key: k.into(),
            label: t(label).into(),
            count: for_orient.iter().filter(|e| turned(e, k)).count() as i32,
            ..Default::default()
        })
        .collect();
        g.set_orients(ModelRc::new(VecModel::from(orients)));
        base.retain(|e| turned(e, &orient));

        let for_cats: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| in_size(e, &size) && in_color(e))
            .collect();
        let mut cats = vec![DcCat {
            key: "".into(),
            label: t("dc.cat.all").into(),
            count: for_cats.len() as i32,
            ..Default::default()
        }];
        for (k, _) in store::CATEGORIES {
            let n = for_cats.iter().filter(|e| e.in_category(k)).count();
            if n > 0 || cat == *k {
                cats.push(DcCat {
                    key: (*k).into(),
                    label: t(&format!("dc.cat.{k}")).into(),
                    count: n as i32,
                    ..Default::default()
                });
            }
        }
        g.set_cats(ModelRc::new(VecModel::from(cats)));

        // Unterfilter der Kategorie: die häufigsten Antworten, Schreibweise der ersten.
        let for_subs: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| in_cat(e) && in_size(e, &size) && in_color(e))
            .collect();
        let mut groups: Vec<(String, String, i32)> = Vec::new();
        if !cat.is_empty() && !sub_key.is_empty() {
            for e in &for_subs {
                for (k, label) in subs_of(e) {
                    match groups.iter_mut().find(|g| g.0 == k) {
                        Some(g) => g.2 += 1,
                        None => groups.push((k, label, 1)),
                    }
                }
            }
            if !sub.is_empty() && !groups.iter().any(|g| g.0 == sub) {
                groups.push((sub.clone(), sub.clone(), 0));
            }
            groups.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
            groups.truncate(30);
        }
        let sub_label = groups
            .iter()
            .find(|g| g.0 == sub)
            .map(|g| g.1.clone())
            .unwrap_or_else(|| sub.clone());
        let subs: Vec<DcCat> = if groups.is_empty() {
            Vec::new()
        } else {
            std::iter::once(DcCat {
                key: "".into(),
                label: t("dc.sub.all").into(),
                count: for_subs.len() as i32,
                ..Default::default()
            })
            .chain(groups.into_iter().map(|(k, label, n)| DcCat {
                key: k.into(),
                label: label.into(),
                count: n,
                ..Default::default()
            }))
            .collect()
        };
        g.set_sub_title(t(&format!("dc.sub.{sub_key}")).into());
        g.set_subs(ModelRc::new(VecModel::from(subs)));

        // Größen: alle vorkommenden, dazu die des eigenen Displays und die gewählte.
        let in_c: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| in_cat(e) && in_sub(e) && in_color(e))
            .collect();
        let mut classes: Vec<Option<(u32, u32)>> = in_c.iter().map(|e| class_of(e)).collect();
        classes.extend(mine.map(Some));
        let size_class = size
            .split_once('x')
            .and_then(|(a, b)| store::size_class(a.parse().unwrap_or(0), b.parse().unwrap_or(0)));
        if size_class.is_some() {
            classes.push(size_class);
        }
        classes.sort();
        classes.dedup();
        // Eigenes Display zuerst, dann nach Seitenverhältnis und Fläche, „beliebig“ zuletzt.
        let order = |c: &Option<(u32, u32)>| -> (u8, f32, u32) {
            match c {
                None => (2, 0.0, 0),
                Some(x) if Some(*x) == mine => (0, 0.0, 0),
                Some(x) => (1, ratio_value(*x), x.0 * x.1),
            }
        };
        classes.sort_by(|a, b| {
            let (x, y) = (order(a), order(b));
            x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)).then(x.2.cmp(&y.2))
        });
        let mut sizes = vec![DcCat {
            key: "".into(),
            label: t("dc.size.all").into(),
            count: in_c.len() as i32,
            ..Default::default()
        }];
        for c in classes {
            let k = class_key(c);
            let n = in_c.iter().filter(|e| in_size(e, &k)).count();
            if n == 0 && c.is_none() && size != k {
                continue;
            }
            let (label, sub) = class_label(c);
            let is_mine = mine_key.as_deref() == Some(k.as_str());
            sizes.push(DcCat {
                key: k.into(),
                label: label.into(),
                sub: match (is_mine, sub.is_empty()) {
                    (true, true) => t("dc.size.mine"),
                    (true, false) => format!("{} \u{b7} {}", t("dc.size.mine"), sub),
                    _ => sub,
                }
                .into(),
                count: n as i32,
                mine: is_mine,
                ..Default::default()
            });
        }
        g.set_sizes(ModelRc::new(VecModel::from(sizes)));

        // Farben: nur vorkommende (und die gewählte).
        let for_colors: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| in_cat(e) && in_sub(e) && in_size(e, &size))
            .collect();
        let mut colors = Vec::new();
        for (k, rgb) in store::COLORS {
            let n = for_colors
                .iter()
                .filter(|e| e.has_value("color", k) || e.has_value("accent", k))
                .count();
            if n > 0 || color == *k {
                colors.push(DcCat {
                    key: (*k).into(),
                    label: t(&format!("col.{k}")).into(),
                    count: n as i32,
                    swatch: slint::Color::from_rgb_u8(
                        (rgb >> 16) as u8,
                        (rgb >> 8) as u8,
                        *rgb as u8,
                    ),
                    has_swatch: true,
                    ..Default::default()
                });
            }
        }
        // Frei eingegebene Farben („Türkis-Grün“): häufigste Schreibweise, ohne Farbpunkt.
        let mut free: Vec<(String, String, i32)> = Vec::new();
        for e in &for_colors {
            for v in e.all_colors() {
                if store::COLORS.iter().any(|c| c.0 == v) {
                    continue;
                }
                let k = terms::key(&v);
                let v = terms::label(&v);
                match free.iter_mut().find(|f| f.0 == k) {
                    Some(f) => f.2 += 1,
                    None => free.push((k, v, 1)),
                }
            }
        }
        if !color.is_empty()
            && !store::COLORS.iter().any(|c| c.0 == color)
            && !free.iter().any(|f| f.0 == color)
        {
            free.push((color.clone(), color.clone(), 0));
        }
        free.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        free.truncate(20);
        for (k, label, n) in free {
            let rgb = store::guess_color(&label);
            colors.push(DcCat {
                key: k.into(),
                count: n,
                swatch: rgb.map_or(slint::Color::default(), |c| {
                    slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
                }),
                has_swatch: rgb.is_some(),
                label: label.into(),
                ..Default::default()
            });
        }
        if !colors.is_empty() {
            colors.insert(
                0,
                DcCat {
                    key: "".into(),
                    label: t("dc.color.all").into(),
                    count: for_colors.len() as i32,
                    ..Default::default()
                },
            );
        }
        g.set_colors(ModelRc::new(VecModel::from(colors)));
        // Sprachen: gezählt mit allen anderen Filtern, ohne die Sprache selbst.
        let for_lang: Vec<&Entry> = base
            .iter()
            .copied()
            .filter(|e| in_size(e, &size) && in_cat(e) && in_sub(e) && in_tone(e))
            .collect();
        let mut langs: Vec<DcCat> = store::LANGUAGES
            .iter()
            .filter_map(|k| {
                let n = for_lang
                    .iter()
                    .filter(|e| e.has_value(store::LANGUAGE_KEY, k))
                    .count();
                (n > 0 || lang == *k).then(|| DcCat {
                    key: (*k).into(),
                    label: lang_label(k).into(),
                    count: n as i32,
                    ..Default::default()
                })
            })
            .collect();
        if !langs.is_empty() {
            langs.insert(
                0,
                DcCat {
                    key: "".into(),
                    label: t("dc.lang.all").into(),
                    count: for_lang.len() as i32,
                    ..Default::default()
                },
            );
        }
        g.set_langs(ModelRc::new(VecModel::from(langs)));

        // Aktive Filter als Chips.
        let chip = |key: &str, label: String| DcCat {
            key: key.into(),
            label: label.into(),
            ..Default::default()
        };
        let mut chips = Vec::new();
        if !query.is_empty() {
            chips.push(chip("query", tf("dc.chip.query", &[("0", &query)])));
        }
        if !cat.is_empty() {
            chips.push(chip("cat", t(&format!("dc.cat.{cat}"))));
        }
        if !sub.is_empty() {
            chips.push(chip("sub", sub_label));
        }
        if !size.is_empty() {
            let label = if size == "any" {
                t("dc.size.any")
            } else {
                class_label(size_class).0
            };
            chips.push(chip("size", label));
        }
        if !orient.is_empty() {
            chips.push(chip("orient", t(&format!("dc.orient.{orient}"))));
        }
        if !lang.is_empty() {
            chips.push(chip("lang", lang_label(&lang)));
        }
        if !color.is_empty() {
            chips.push(chip("color", t(&format!("col.{color}"))));
        }
        if !author.is_empty() {
            chips.push(chip("author", tf("dc.chip.author", &[("0", &author)])));
        }
        if hide_installed {
            chips.push(chip("installed", t("dc.hide_installed")));
        }
        let exists = |id: &String| self.discover.entries.iter().any(|e| &e.id == id);
        let list_name = |k: &str| -> String {
            super::lists::list_index(k)
                .and_then(|i| self.settings.collections.get(i))
                .map(|l| l.name.clone())
                .unwrap_or_default()
        };
        if !list.is_empty() {
            chips.push(chip("list", list_name(&list)));
        }

        // Seitenleiste „Meine Sammlungen“ (gezählt: nur vorhandene Themes).
        let mut lists = Vec::new();
        for (i, l) in self.settings.collections.iter().enumerate() {
            lists.push(DcCat {
                key: format!("c{i}").into(),
                label: l.name.clone().into(),
                count: l.ids.iter().filter(|i| exists(i)).count() as i32,
                ..Default::default()
            });
        }
        g.set_lists(ModelRc::new(VecModel::from(lists)));

        // Kopf über der Liste: Autorenseite oder Sammlung.
        if !author.is_empty() {
            let mine: Vec<&Entry> = self
                .discover
                .entries
                .iter()
                .filter(|e| e.author == author)
                .collect();
            let likes: u32 = mine
                .iter()
                .map(|e| self.discover.votes.get(&e.id).map_or(0, |v| v.0))
                .sum();
            g.set_head_kind(1);
            g.set_head_title(author.clone().into());
            g.set_head_initial(
                author
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default()
                    .into(),
            );
            g.set_head_sub(
                tf(
                    "dc.author.sub",
                    &[("0", &mine.len().to_string()), ("1", &likes.to_string())],
                )
                .into(),
            );
        } else if !list.is_empty() {
            let n = list_ids.as_ref().map_or(0, |l| {
                self.discover
                    .entries
                    .iter()
                    .filter(|e| l.contains(e.id.as_str()))
                    .count()
            });
            g.set_head_kind(3);
            g.set_head_title(list_name(&list).into());
            g.set_head_list(super::lists::list_index(&list).map_or(-1, |i| i as i32));
            g.set_head_sub(tf("dc.list.sub", &[("0", &n.to_string())]).into());
        } else {
            g.set_head_kind(0);
        }
        g.set_chips(ModelRc::new(VecModel::from(chips)));

        if self.discover.feed.is_empty() && !self.discover.entries.is_empty() {
            if self.discover.feed_seed == 0 {
                self.discover.feed_seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |d| d.as_secs() | 1);
            }
            self.discover.feed = self.build_feed(&|e| mine.is_some() && class_of(e) == mine);
        }
        let mut v: Vec<&Entry> = base
            .into_iter()
            .filter(|e| in_size(e, &size) && in_cat(e) && in_sub(e) && in_color(e))
            .collect();
        let votes = |e: &Entry| self.discover.votes.get(&e.id).copied().unwrap_or((0, 0));
        let trend = |e: &Entry| self.discover.trend.get(&e.id).copied().unwrap_or((0, 0));
        let downloads = |e: &Entry| self.discover.stats.get(&e.id).map_or(0, |s| s.0);
        let popular = |e: &Entry| {
            let (u, d) = votes(e);
            store::wilson(u, d)
        };
        match g.get_sort() {
            1 => v.sort_by_key(|e| e.title.to_lowercase()),
            2 => v.sort_by_key(|e| e.author.to_lowercase()),
            3 => v.sort_by(|a, b| {
                popular(b)
                    .total_cmp(&popular(a))
                    .then(votes(b).0.cmp(&votes(a).0))
                    .then(b.added.cmp(&a.added))
            }),
            4 => v.sort_by(|a, b| {
                let (x, y) = (trend(a), trend(b));
                (y.0 as i64 - y.1 as i64)
                    .cmp(&(x.0 as i64 - x.1 as i64))
                    .then(y.0.cmp(&x.0))
                    .then(popular(b).total_cmp(&popular(a)))
                    .then(b.added.cmp(&a.added))
            }),
            5 => v.sort_by(|a, b| downloads(b).cmp(&downloads(a)).then(b.added.cmp(&a.added))),
            6 => v.sort_by(|a, b| b.added.cmp(&a.added)),
            _ => v.sort_by_key(|e| self.discover.feed.get(&e.id).copied().unwrap_or(usize::MAX)),
        }
        // Mit Suche: bester Treffer zuerst, bei Gleichstand die gewählte Sortierung.
        if !query.is_empty() {
            v.sort_by_key(|e| std::cmp::Reverse(scores.get(e.id.as_str()).copied().unwrap_or(0)));
        }

        // Ein Album (dasselbe Theme in mehreren Größen) ist eine Kachel. Gezeigt wird die
        // gewählte Größe, sonst die passende, sonst die erste in der Sortierung.
        let selected = g.get_selected().to_string();
        let mut albums: Vec<(String, &Entry)> = Vec::new();
        for e in v {
            let key = store::album_key(e);
            match albums.iter_mut().find(|a| a.0 == key) {
                Some(a) => {
                    if e.id == selected || (a.1.id != selected && !fits(a.1) && fits(e)) {
                        a.1 = e;
                    }
                }
                None => albums.push((key, e)),
            }
        }
        let v: Vec<&Entry> = albums.iter().map(|a| a.1).collect();
        // Je Album: (Themes, verschiedene Größen).
        let mut sizes_of: HashMap<String, (usize, HashSet<(u32, u32)>)> = HashMap::new();
        for e in &self.discover.entries {
            let a = sizes_of.entry(store::album_key(e)).or_default();
            a.0 += 1;
            a.1.insert((e.width, e.height));
        }

        // Seiten
        let per = if g.get_full_view() {
            PAGE_FULL
        } else {
            PAGE_TILES
        };
        let pages = v.len().div_ceil(per).max(1);
        let page = (g.get_page().max(0) as usize).min(pages - 1);
        g.set_page(page as i32);
        g.set_pages(pages as i32);
        g.set_found(v.len() as i32);
        let shown: Vec<&Entry> = v.iter().skip(page * per).take(per).copied().collect();
        self.discover.page_ids = shown.iter().map(|e| e.id.clone()).collect();
        let items: Vec<DcItem> = shown
            .iter()
            .map(|e| {
                let mut item = self.dc_item(e, fits(e));
                let (n, sizes) = &sizes_of[&store::album_key(e)];
                if !size.is_empty() {
                    // Nach Größe gefiltert: nur diese Größe zählt.
                } else if sizes.len() > 1 {
                    item.album = tf("dc.album.badge", &[("0", &sizes.len().to_string())]).into();
                } else if *n > 1 {
                    item.album = tf("dc.album.versions", &[("0", &n.to_string())]).into();
                }
                item
            })
            .collect();

        // Rechte Spalte: gewähltes Theme (auch außerhalb der Seite) und ähnliche.
        let current_lists: Vec<DcCat> = self
            .settings
            .collections
            .iter()
            .map(|l| DcCat {
                label: l.name.clone().into(),
                count: l.ids.len() as i32,
                mine: l.ids.contains(&selected),
                ..Default::default()
            })
            .collect();
        g.set_current_lists(ModelRc::new(VecModel::from(current_lists)));
        match self.discover.entries.iter().find(|e| e.id == selected) {
            Some(e) => {
                g.set_current(self.dc_item(e, fits(e)));
                g.set_has_current(true);
                let key = store::album_key(e);
                let mut all: Vec<&Entry> = self
                    .discover
                    .entries
                    .iter()
                    .filter(|x| store::album_key(x) == key)
                    // Bei gewählter Größe nur die, die dazu passen.
                    .filter(|x| size.is_empty() || x.id == e.id || class_key(class_of(x)) == size)
                    .collect();
                all.sort_by_key(|x| std::cmp::Reverse((x.width * x.height, x.width)));
                let variants: Vec<DcCat> = if all.len() < 2 {
                    Vec::new()
                } else {
                    all.iter()
                        .map(|x| {
                            let res = class_of(x).map_or_else(|| t("dc.size.any"), res_text);
                            DcCat {
                                key: x.id.clone().into(),
                                label: res.into(),
                                sub: x.title.clone().into(),
                                mine: x.id == e.id,
                                ..Default::default()
                            }
                        })
                        .collect()
                };
                g.set_variants(ModelRc::new(VecModel::from(variants)));
            }
            None => {
                g.set_has_current(false);
                g.set_variants(ModelRc::new(VecModel::from(Vec::<DcCat>::new())));
            }
        }

        g.set_signed_in(self.discover.signed_in);
        g.set_total(self.discover.entries.len() as i32);
        g.set_state(self.discover.state);
        g.set_message(self.discover.message.clone().into());
        let model = Rc::new(VecModel::from(items));
        g.set_items(ModelRc::from(model.clone()));
        self.discover.items = Some(model);
        self.discover_images();
        self.push_library_meta();
    }
}

/// Ähnliche Themes: gleiche Antwort auf die erste Frage (z. B. derselbe Anime) zählt am meisten,
/// dann Kategorie, Farbe, Displaygröße und Autor.
/// Urheber, wie „Entdecken“ ihn zeigt: Bei umgewandelten Themes steht zuerst, wer das
/// Original gemacht hat, damit der Credit nicht nur in den Details steht.
fn byline(e: &Entry) -> String {
    let orig = e.original_author.trim();
    if e.ported_from.is_empty() || orig.is_empty() || orig.eq_ignore_ascii_case(e.author.trim()) {
        return e.author.clone();
    }
    t("dc.credit")
        .replace("{orig}", orig)
        .replace("{by}", &e.author)
}

/// GIF in Einzelbilder zerlegen (im Ladefaden). `None`, wenn kaputt, zu groß oder unbewegt.
fn decode_gif(bytes: &[u8]) -> Option<Vec<(SharedPixelBuffer<Rgba8Pixel>, u32)>> {
    use image::AnimationDecoder;
    let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let mut out = Vec::new();
    for f in dec.into_frames().take(ANIM_MAX_FRAMES + 1) {
        let f = f.ok()?;
        let (n, d) = f.delay().numer_denom_ms();
        let ms = n.checked_div(d).unwrap_or(100);
        let buf = f.into_buffer();
        if buf.width() > 1024 || buf.height() > 1024 {
            return None;
        }
        out.push((
            SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                buf.as_raw(),
                buf.width(),
                buf.height(),
            ),
            ms,
        ));
    }
    (out.len() > 1 && out.len() <= ANIM_MAX_FRAMES).then_some(out)
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<Dc>();
    g.on_opened(|| {
        with_app(|a| a.discover_opened());
    });
    g.on_refresh(|| {
        with_app(|a| a.discover_refresh());
    });
    g.on_filter_changed(|| {
        with_app(|a| a.discover_filter_changed());
    });
    g.on_page_changed(|| {
        with_app(|a| a.push_discover());
    });
    g.on_pick(|id| {
        with_app(|a| {
            if let Some(w) = &a.window
                && w.global::<Dc>().get_live_id() != id
            {
                a.live_stop();
            }
            a.push_discover();
            a.discover_anim_update();
            a.live_auto(id.as_str());
        });
    });
    g.on_hover(|id, on| {
        with_app(|a| a.discover_hover(id.to_string(), on));
    });
    g.on_chip_remove(|k| {
        with_app(|a| a.discover_chip_remove(k.as_str()));
    });
    g.on_reset_filters(|| {
        with_app(|a| a.discover_reset());
    });
    g.on_vote(|id, v| {
        with_app(|a| a.vote(id.to_string(), v));
    });
    g.on_sign_in(|| {
        with_app(|a| a.vote_login());
    });
    g.on_report(|id, reason, text| {
        with_app(|a| a.report(id.to_string(), reason, text.to_string()));
    });
    g.on_download(|id| {
        with_app(|a| a.discover_download(id.to_string()));
    });
    g.on_remove(|id| {
        with_app(|a| a.discover_remove(id.to_string()));
    });
    g.on_fork(|id| {
        crate::editor::confirm_discard(move || {
            with_app(|a| a.discover_fork(id.to_string()));
        });
    });
    g.on_show_in_library(|id| {
        with_app(|a| a.discover_show(id.to_string()));
    });
    g.on_open_repo(|| {
        with_app(|a| {
            if let Some(w) = &a.window {
                w.set_tab(0);
            }
            a.show_toast(t("dc.share_hint"));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_animation_plays_back_frame_by_frame() {
        let mut theme = de_theme::edit::blank(800, 200, "Test");
        theme.layers.push(
            de_theme::edit::new_layer("ring", &theme.canvas)
                .unwrap()
                .into(),
        );
        let pkg = de_theme::Package {
            theme,
            assets: Default::default(),
        };
        let gif = de_ui::share_pack::preview_gif(&pkg, true).expect("Ring bewegt sich");
        let frames = decode_gif(&gif).expect("lesbar");
        assert_eq!(frames.len(), 36);
        assert!(
            frames.iter().all(|(_, ms)| (70..=100).contains(ms)),
            "etwa 12 Bilder/s"
        );
        assert!(decode_gif(b"GIF89a kaputt").is_none());
    }

    fn entry(display: &str, w: u32, h: u32) -> Entry {
        Entry {
            display: display.into(),
            width: w,
            height: h,
            ..Default::default()
        }
    }

    #[test]
    fn converted_themes_credit_the_original_author_first() {
        let mk = |ported: &str, orig: &str| Entry {
            author: "VeridonNetzwerk".into(),
            ported_from: ported.into(),
            original_author: orig.into(),
            ..Default::default()
        };
        assert_eq!(byline(&mk("", "")), "VeridonNetzwerk");
        assert_eq!(
            byline(&mk("TURZX (.turtheme)", "veridonnetzwerk")),
            "VeridonNetzwerk"
        );
        let b = byline(&mk("TURZX (.turtheme)", "varaci"));
        assert!(
            b.starts_with("varaci") && b.ends_with("VeridonNetzwerk"),
            "{b}"
        );
    }

    #[test]
    fn eight_eight_and_nine_two_share_a_size() {
        let a = class_of(&entry("turzx-8.8-usb", 0, 0));
        let b = class_of(&entry("turzx-9.2-usb", 0, 0));
        assert_eq!(a, Some((1920, 480)));
        assert_eq!(a, b);
        // Nur der sichtbare Bereich des 9,2" zählt genauso; hochkant ist eine eigene Größe.
        assert_eq!(class_of(&entry("", 1920, 464)), a);
        assert_eq!(class_of(&entry("", 464, 1920)), Some((480, 1920)));
        assert_eq!(class_of(&entry("", 0, 0)), None);
        assert_eq!(class_of(&entry("turzx-9.2-a092-usb", 0, 0)), a);
        // 11,3" (440 breit) ist eine eigene Größe.
        assert_eq!(class_of(&entry("turzx-11.3-usb", 0, 0)), Some((1920, 440)));
        assert_eq!(
            class_label(a),
            ("4:1".to_string(), "1920 \u{d7} 480".to_string())
        );
        assert_eq!(ratio_text((1080, 1920)), "16:9");
        assert_eq!(ratio_text((320, 480)), "3:2");
        assert_eq!(ratio_text((440, 1920)), "4,36:1");
    }
}
