// SPDX-License-Identifier: GPL-3.0-or-later
//! „Entdecken“: Liste aus dem Theme-Repository laden, filtern, herunterladen.

use super::*;
use crate::{Dc, DcCat, DcItem};
use de_devices::catalog::Catalog;
use de_ui::store::{self, Entry};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Default)]
pub struct State {
    entries: Vec<Entry>,
    previews: HashMap<String, Image>,
    /// 0 nicht geladen, 1 lädt, 2 fertig, 3 Fehler
    state: i32,
    message: String,
    downloading: HashSet<String>,
    failed: HashSet<String>,
    /// Heruntergeladene Themes: Kennung → Bibliothekseintrag
    in_library: HashMap<String, u64>,
    /// Bewertungen vom Server: Kennung → (Likes, Dislikes)
    pub(super) votes: HashMap<String, (u32, u32)>,
    /// Eigene Stimmen (1 Like, -1 Dislike), nur angemeldet.
    pub(super) my_votes: HashMap<String, i32>,
    pub(super) signed_in: bool,
}

fn themes_dir(dir: &Path) -> PathBuf {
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

/// Größenklasse eines Eintrags: aus seiner Auflösung, sonst aus dem Display, für das er gemacht
/// ist. `None`: für beliebige Größen.
fn class_of(e: &Entry) -> Option<(u32, u32)> {
    store::size_class(e.width, e.height)
        .or_else(|| catalog().find(&e.display).and_then(fb_class))
        .map(canon)
}

fn class_key(c: Option<(u32, u32)>) -> String {
    c.map_or_else(|| "any".into(), |(a, b)| format!("{a}x{b}"))
}

/// Alle Zollgrößen bekannter Displays mit dieser Auflösung, aufsteigend (8,8 und 9,2 teilen sich
/// 480×1920 und damit ihre Themes).
fn inches(c: (u32, u32)) -> Vec<String> {
    let mut v: Vec<&str> = catalog()
        .models()
        .iter()
        .filter(|m| model_class(m) == Some(c))
        .filter_map(|m| store::inch_of(&m.name))
        .collect();
    v.sort_by(|a, b| store::inch_value(a).total_cmp(&store::inch_value(b)));
    v.dedup_by(|a, b| store::inch_value(a) == store::inch_value(b));
    let en = de_ui::i18n::current() == de_ui::i18n::Lang::En;
    v.into_iter()
        .map(|s| {
            let s = if en {
                s.replace(',', ".")
            } else {
                s.replace('.', ",")
            };
            format!("{s}\u{2033}")
        })
        .collect()
}

fn res_text((a, b): (u32, u32)) -> String {
    format!("{b} \u{d7} {a}")
}

/// Beschriftung einer Größenklasse: (Zollgrößen, Auflösung); ohne bekannte Zollgröße nur die
/// Auflösung.
fn class_label(c: Option<(u32, u32)>) -> (String, String) {
    let Some(c) = c else {
        return (t("dc.size.any"), String::new());
    };
    let i = inches(c);
    if i.is_empty() {
        (res_text(c), String::new())
    } else {
        (i.join(" \u{b7} "), res_text(c))
    }
}

/// Antworten aus dem Fragebogen als Zeilen („Anime: Naruto“).
fn detail_lines(e: &Entry) -> String {
    let mut keys: Vec<&str> = store::questions(&e.category).to_vec();
    keys.push("color");
    keys.iter()
        .filter_map(|k| {
            let v = e.details.get(*k)?;
            let v = if *k == "color" {
                t(&format!("col.{v}"))
            } else {
                v.clone()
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

    fn discover_refresh(&mut self) {
        if self.discover.state == 1 {
            return;
        }
        self.discover.state = 1;
        self.discover.message = store::INDEX_URL.to_string();
        self.push_discover();
        std::thread::spawn(|| {
            let r =
                store::get(store::INDEX_URL, store::MAX_INDEX).and_then(|b| store::parse_index(&b));
            post(move |a| a.discover_loaded(r));
        });
    }

    fn discover_loaded(&mut self, r: Result<Vec<Entry>, String>) {
        match r {
            Ok(v) => {
                self.discover.state = 2;
                self.discover.message.clear();
                self.discover.entries = v;
                self.discover_scan_library();
                self.votes_reload();
                // Vorschaubilder nacheinander im Hintergrund holen.
                let jobs: Vec<(String, String)> = self
                    .discover
                    .entries
                    .iter()
                    .filter(|e| {
                        !e.preview.is_empty() && !self.discover.previews.contains_key(&e.id)
                    })
                    .map(|e| (e.id.clone(), store::url_of(&e.preview)))
                    .collect();
                if !jobs.is_empty() {
                    std::thread::spawn(move || {
                        for (id, url) in jobs {
                            let Ok(bytes) = store::get(&url, store::MAX_PREVIEW) else {
                                continue;
                            };
                            let Ok(img) = image::load_from_memory(&bytes) else {
                                continue;
                            };
                            // Volle Größe (für die Vollansicht), nur sehr große verkleinert.
                            let img =
                                if img.width().max(img.height()) > de_theme::package::PREVIEW_MAX {
                                    img.thumbnail(
                                        de_theme::package::PREVIEW_MAX,
                                        de_theme::package::PREVIEW_MAX,
                                    )
                                } else {
                                    img
                                }
                                .to_rgba8();
                            post(move |a| a.discover_preview(id, img));
                        }
                    });
                }
            }
            Err(e) => {
                self.discover.state = 3;
                self.discover.message = e;
            }
        }
        self.push_discover();
    }

    fn discover_preview(&mut self, id: String, img: image::RgbaImage) {
        let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            img.as_raw(),
            img.width(),
            img.height(),
        );
        self.discover.previews.insert(id, Image::from_rgba8(buf));
        self.push_discover();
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

    fn discover_done(&mut self, id: String, r: Result<PathBuf, String>) {
        self.discover.downloading.remove(&id);
        match r {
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
                    self.discover.in_library.insert(id.clone(), lib_id);
                    self.schedule_save();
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

    fn discover_show(&mut self, id: String) {
        if let Some(lib) = self.discover.in_library.get(&id).copied() {
            if let Some(w) = &self.window {
                w.set_tab(0);
            }
            self.select_tile(lib);
        }
    }

    pub(super) fn push_discover(&self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<Dc>();
        let q = g.get_query().to_lowercase();
        let model = self.current_model();
        let full = self.full_size();
        let fits = |e: &Entry| -> bool {
            match (&model, full) {
                (Some(m), _) if !e.display.is_empty() && e.display == m.id => true,
                // gleiche Größenklasse (z. B. 8,8" und 9,2")
                (Some(m), _) if class_of(e).is_some() && class_of(e) == model_class(m) => true,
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
        let base: Vec<&Entry> = self
            .discover
            .entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.title.to_lowercase().contains(&q)
                    || e.author.to_lowercase().contains(&q)
                    || e.tags.iter().any(|t| t.to_lowercase().contains(&q))
                    || e.details.values().any(|v| v.to_lowercase().contains(&q))
                    || e.details
                        .get("color")
                        .is_some_and(|c| t(&format!("col.{c}")).to_lowercase().contains(&q))
            })
            .collect();
        // Seitenleiste wie in Wallpaper Engine: jede Gruppe zählt mit den übrigen Filtern.
        let cat = g.get_category().to_string();
        let size = g.get_size().to_string();
        let sub = g.get_sub().to_string();
        let color = g.get_color().to_string();
        let mine = model.as_ref().and_then(model_class);
        let mine_key = mine.map(|c| class_key(Some(c)));
        let keys: HashMap<&str, String> = base
            .iter()
            .map(|e| (e.id.as_str(), class_key(class_of(e))))
            .collect();
        // Themes für beliebige Größen passen in jede Größe.
        let in_size = |e: &Entry, s: &str| -> bool {
            let k = keys[e.id.as_str()].as_str();
            s.is_empty() || k == s || (k == "any" && s != "any")
        };
        let in_cat = |e: &Entry| cat.is_empty() || e.category == cat;
        // Unterfilter: erste Frage der Kategorie (z. B. welcher Anime), ohne Groß/klein.
        let sub_key = store::questions(&cat).first().copied().unwrap_or("");
        let sub_of = |e: &Entry| -> Option<String> {
            e.details
                .get(sub_key)
                .map(|v| v.trim().to_lowercase())
                .filter(|v| !v.is_empty())
        };
        let in_sub = |e: &Entry| sub.is_empty() || sub_of(e).as_deref() == Some(sub.as_str());
        let in_color = |e: &Entry| {
            color.is_empty() || e.details.get("color").map(String::as_str) == Some(color.as_str())
        };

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
            let n = for_cats.iter().filter(|e| e.category == *k).count();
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
                let Some(k) = sub_of(e) else { continue };
                match groups.iter_mut().find(|g| g.0 == k) {
                    Some(g) => g.2 += 1,
                    None => groups.push((k, e.details[sub_key].trim().to_string(), 1)),
                }
            }
            if !sub.is_empty() && !groups.iter().any(|g| g.0 == sub) {
                groups.push((sub.clone(), sub.clone(), 0));
            }
            groups.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
            groups.truncate(30);
        }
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
        if let Some((a, b)) = size.split_once('x') {
            classes.push(store::size_class(
                a.parse().unwrap_or(0),
                b.parse().unwrap_or(0),
            ));
        }
        classes.sort();
        classes.dedup();
        // Eigenes Display zuerst, dann nach Zoll bzw. Fläche, „beliebig“ zuletzt.
        let order = |c: &Option<(u32, u32)>| -> (u8, f32, u32) {
            match c {
                None => (2, 0.0, 0),
                Some(x) if Some(*x) == mine => (0, 0.0, 0),
                Some(x) => (
                    1,
                    inches(*x).first().map_or(f32::MAX, |s| {
                        store::inch_value(s.trim_end_matches('\u{2033}'))
                    }),
                    x.0 * x.1,
                ),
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
                .filter(|e| e.details.get("color").map(String::as_str) == Some(*k))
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

        let mut v: Vec<&Entry> = base
            .into_iter()
            .filter(|e| in_size(e, &size) && in_cat(e) && in_sub(e) && in_color(e))
            .collect();
        let votes = |e: &Entry| self.discover.votes.get(&e.id).copied().unwrap_or((0, 0));
        match g.get_sort() {
            1 => v.sort_by_key(|e| e.title.to_lowercase()),
            2 => v.sort_by_key(|e| e.author.to_lowercase()),
            3 => v.sort_by(|a, b| {
                let (x, y) = (votes(a), votes(b));
                (y.0 as i64 - y.1 as i64)
                    .cmp(&(x.0 as i64 - x.1 as i64))
                    .then(y.0.cmp(&x.0))
                    .then(b.added.cmp(&a.added))
            }),
            _ => v.sort_by(|a, b| b.added.cmp(&a.added)),
        }
        let items: Vec<DcItem> = v
            .iter()
            .map(|e| {
                let state = if self.discover.downloading.contains(&e.id) {
                    1
                } else if self.discover.in_library.contains_key(&e.id) {
                    2
                } else if self.discover.failed.contains(&e.id) {
                    3
                } else {
                    0
                };
                let preview = self.discover.previews.get(&e.id).cloned();
                DcItem {
                    id: e.id.clone().into(),
                    title: e.title.clone().into(),
                    author: e.author.clone().into(),
                    description: e.description.clone().into(),
                    tags: e.tags.join(", ").into(),
                    category: t(&format!("dc.cat.{}", e.category)).into(),
                    display: match (catalog().find(&e.display), class_of(e)) {
                        (Some(m), Some(c)) => {
                            format!("{} {} ({})", m.vendor, m.name, res_text(c))
                        }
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
                    ported: if e.ported_from.is_empty() {
                        String::new()
                    } else {
                        format!("{} · {}", e.ported_from, e.original_author)
                    }
                    .into(),
                    has_preview: preview.is_some(),
                    aspect: preview.as_ref().map_or(4.0, |p| {
                        let s = p.size();
                        s.width as f32 / s.height.max(1) as f32
                    }),
                    preview: preview.unwrap_or_default(),
                    fits: fits(e),
                    state,
                    details: detail_lines(e).into(),
                    up: votes(e).0 as i32,
                    down: votes(e).1 as i32,
                    my_vote: self.discover.my_votes.get(&e.id).copied().unwrap_or(0),
                }
            })
            .collect();
        g.set_signed_in(self.discover.signed_in);
        g.set_total(self.discover.entries.len() as i32);
        g.set_state(self.discover.state);
        g.set_message(self.discover.message.clone().into());
        g.set_items(ModelRc::new(VecModel::from(items)));
    }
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
        with_app(|a| {
            // Ansicht (Kacheln / Vollansicht) merken.
            let full = a.window.as_ref().map(|w| w.global::<Dc>().get_full_view());
            if let Some(full) = full.filter(|f| *f != a.settings.discover_full_view) {
                a.settings.discover_full_view = full;
                a.schedule_save();
            }
            a.push_discover();
        });
    });
    g.on_vote(|id, v| {
        with_app(|a| a.vote(id.to_string(), v));
    });
    g.on_sign_in(|| {
        with_app(|a| a.vote_login());
    });
    g.on_download(|id| {
        with_app(|a| a.discover_download(id.to_string()));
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

    fn entry(display: &str, w: u32, h: u32) -> Entry {
        Entry {
            display: display.into(),
            width: w,
            height: h,
            ..Default::default()
        }
    }

    #[test]
    fn eight_eight_and_nine_two_share_a_size() {
        let a = class_of(&entry("turzx-8.8-usb", 0, 0));
        let b = class_of(&entry("turzx-9.2-usb", 0, 0));
        assert_eq!(a, Some((480, 1920)));
        assert_eq!(a, b);
        // Querformat und nur der sichtbare Bereich des 9,2" zählen genauso.
        assert_eq!(class_of(&entry("", 1920, 480)), a);
        assert_eq!(class_of(&entry("", 464, 1920)), a);
        assert_eq!(class_of(&entry("", 0, 0)), None);
        assert_eq!(class_of(&entry("turzx-9.2-a092-usb", 0, 0)), a);
        // 11,3" (440 breit) ist eine eigene Größe.
        assert_eq!(class_of(&entry("turzx-11.3-usb", 0, 0)), Some((440, 1920)));
        let i = inches((480, 1920));
        assert!(i.iter().any(|s| s.starts_with("8,8")), "{i:?}");
        assert!(i.iter().any(|s| s.starts_with("9,2")), "{i:?}");
        assert_eq!(class_label(a).1, "1920 \u{d7} 480");
    }
}
