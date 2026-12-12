// SPDX-License-Identifier: GPL-3.0-or-later
//! Konverter-Seite: fremdes Theme öffnen, Bericht zeigen, als `.detheme` speichern,
//! anzeigen oder im Editor öffnen. Export: Theme in der Karte wählen (umgewandeltes, das im
//! Editor oder eins aus der Bibliothek), Format im Windows-Dialog „Speichern unter“ bei
//! „Dateityp“.

use crate::editor::{file_stem_for, themes_dir};
use crate::{AppWindow, Cv, CvEntry, CvFont};
use de_convert::{Imported, Status};
use de_ui::i18n::{self, Lang, t, tf};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::path::{Path, PathBuf};

/// Exportformate im Feld „Dateityp“: Schlüssel, Name (Sprachschlüssel), Endung. Ordner-Formate
/// (turing, libre-panel) legen einen Ordner mit dem gewählten Namen an.
const FORMATS: &[(&str, &str, &str)] = &[
    ("turzx", "cv.fmt.turzx", "turtheme"),
    ("bezel", "cv.fmt.bezel", "bezeltheme"),
    ("turing", "cv.fmt.turing", "yaml"),
    ("libre", "cv.fmt.libre", "json"),
    ("detheme", "cv.fmt.detheme", "detheme"),
];

#[derive(Default)]
pub struct Converter {
    /// Gewähltes Theme für den Export („conv“, „editor“, „lib:<Nummer>“; leer: Vorschlag).
    pub export_pick: String,
    /// Zuletzt gewähltes Exportformat (steht im Dialog oben).
    last_format: String,
    result: Option<Imported>,
    /// Geöffnete Datei (für „Video auswählen …“).
    source: Option<PathBuf>,
    /// Selbst nachgereichtes Video und Schriften (bleiben für dieselbe Datei erhalten).
    extras: de_convert::Extras,
    /// Schriften, die nicht installiert waren, und was daraus wurde (für dieselbe Datei).
    fonts: Vec<(String, FontState)>,
    /// Schon im Internet gesucht (je Datei nur einmal).
    asked: Vec<String>,
    /// Wohin das Ergebnis gespeichert wurde (dann nicht noch einmal speichern).
    saved: Option<PathBuf>,
    error: String,
}

/// Was mit einer nicht installierten Schrift passiert ist.
#[derive(Debug, Clone, PartialEq)]
enum FontState {
    /// Wird im Internet gesucht.
    Searching,
    /// Aus dem Internet (oder dem Zwischenspeicher davon), mit Lizenz.
    Web(String),
    /// Selbst ausgewählte bzw. neben dem Theme gefundene Datei.
    File(String),
    /// Nicht gefunden (Fehlertext, leer = gibt es dort nicht).
    Missing(String),
    /// Nicht frei herunterladbar, aber auf dafont.com (Seite, Lizenz laut dafont): selbst laden.
    Dafont(String, String),
}

fn font_cache() -> Option<PathBuf> {
    de_core::paths::config_dir().map(|d| d.join("font-cache"))
}

fn german() -> bool {
    i18n::current() == Lang::De
}

impl Converter {
    /// Alles in die Oberfläche schreiben (auch nach einem Sprachwechsel).
    pub fn push(&self, w: &AppWindow) {
        let g = w.global::<Cv>();
        g.set_error(self.error.clone().into());
        g.set_formats(
            FORMATS
                .iter()
                .map(|f| t(f.1))
                .collect::<Vec<_>>()
                .join(" · ")
                .into(),
        );
        let Some(r) = &self.result else {
            g.set_has_result(false);
            return;
        };
        let de = german();
        let t_ = &r.package.theme;
        g.set_has_result(true);
        let rows: Vec<CvFont> = self
            .fonts
            .iter()
            .map(|(fam, st)| {
                let page = match st {
                    FontState::Dafont(p, _) => p.clone(),
                    _ => String::new(),
                };
                let (state, ok, busy) = match st {
                    FontState::Dafont(_, lic) => (
                        tf(
                            "cv.font.dafont",
                            &[("license", if lic.is_empty() { "?" } else { lic })],
                        ),
                        false,
                        false,
                    ),
                    FontState::Searching => (t("cv.font.searching"), false, true),
                    FontState::Web(lic) if lic.is_empty() => (t("cv.font.web"), true, false),
                    FontState::Web(lic) => (format!("{} ({lic})", t("cv.font.web")), true, false),
                    FontState::File(f) if f.is_empty() => (t("cv.font.found"), true, false),
                    FontState::File(f) => (tf("cv.font.file", &[("file", f)]), true, false),
                    FontState::Missing(e) if e.is_empty() => (t("cv.font.missing"), false, false),
                    FontState::Missing(e) => (tf("cv.font.offline", &[("error", e)]), false, false),
                };
                CvFont {
                    page: page.into(),
                    family: fam.clone().into(),
                    state: state.into(),
                    ok,
                    busy,
                }
            })
            .collect();
        g.set_fonts_missing(rows.iter().any(|r| !r.ok && !r.busy));
        g.set_fonts(ModelRc::new(VecModel::from(rows)));
        g.set_video_missing(
            r.report
                .entries
                .iter()
                .any(|e| e.element == "Hintergrundvideo" && e.status == Status::Lost),
        );
        g.set_name(t_.meta.name.clone().into());
        g.set_format(r.format.name().into());
        g.set_size(format!("{} × {}", t_.canvas.width, t_.canvas.height).into());
        let (a, b, c) = r.report.counts();
        g.set_taken(a as i32);
        g.set_approx(b as i32);
        g.set_lost(c as i32);
        // Verlorenes zuerst, dann Angenähertes, dann Übernommenes.
        let mut entries: Vec<CvEntry> = r
            .report
            .entries
            .iter()
            .map(|e| CvEntry {
                element: e.element.clone().into(),
                status: match e.status {
                    Status::Taken => 0,
                    Status::Approx => 1,
                    Status::Lost => 2,
                },
                reason: if de { e.de.clone() } else { e.en.clone() }.into(),
            })
            .collect();
        entries.sort_by_key(|e| -e.status);
        g.set_entries(ModelRc::new(VecModel::from(entries)));
        let notes: Vec<slint::SharedString> = r
            .report
            .notes
            .iter()
            .map(|(d, e)| if de { d.clone() } else { e.clone() }.into())
            .collect();
        g.set_notes(ModelRc::new(VecModel::from(notes)));
        let img = de_theme::Renderer::new(r.package.clone(), de)
            .render(&de_convert::sample_values(), &de_theme::clock::now());
        let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            img.as_raw(),
            img.width(),
            img.height(),
        );
        g.set_preview(Image::from_rgba8(buf));
        g.set_saved(match &self.saved {
            Some(p) => tf(
                "cv.saved",
                &[(
                    "path",
                    &p.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                )],
            )
            .into(),
            None => "".into(),
        });
    }

    /// Datei umwandeln; Fehler landen in der Oberfläche.
    pub fn import(&mut self, p: &Path) {
        if self.source.as_deref() != Some(p) {
            self.extras = Default::default();
            self.fonts.clear();
            self.asked.clear();
        }
        let extras = self.extras.clone();
        self.import_with(p, extras);
    }

    /// Wie `import`, mit selbst gewähltem Hintergrundvideo und Schriften.
    fn import_with(&mut self, p: &Path, extras: de_convert::Extras) {
        let mut extras = extras;
        let mut r = de_convert::import_with(p, &extras);
        // Fehlende Schriften, die schon einmal aus dem Internet kamen: ohne Netz nehmen.
        if let (Ok(i), Some(cache)) = (&r, font_cache()) {
            let mut more = false;
            for fam in &i.report.fonts_missing {
                let files = de_ui::webfonts::cached(fam, &cache);
                if !files.is_empty() {
                    for f in files {
                        if !extras.fonts.contains(&f) {
                            extras.fonts.push(f);
                            more = true;
                        }
                    }
                    self.set_font(fam, FontState::Web(String::new()));
                }
            }
            if more {
                r = de_convert::import_with(p, &extras);
            }
        }
        self.extras = extras;
        if let Ok(i) = &r {
            for fam in &i.report.fonts_missing {
                if !self.fonts.iter().any(|(f, _)| f.eq_ignore_ascii_case(fam)) {
                    self.fonts.push((fam.clone(), FontState::Searching));
                }
            }
            // Was jetzt eingepackt ist, war nicht mehr „fehlend“: Zustand bleibt (Web/Datei).
            for (fam, st) in &mut self.fonts {
                if !i
                    .report
                    .fonts_missing
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(fam))
                    && matches!(st, FontState::Searching | FontState::Missing(_))
                {
                    *st = FontState::File(String::new());
                }
            }
            let new: Vec<String> = self
                .to_search()
                .into_iter()
                .filter(|f| !self.asked.contains(f))
                .collect();
            if !new.is_empty() {
                self.asked.extend(new.iter().cloned());
                search_fonts(p.to_path_buf(), new);
            }
        }
        match r {
            Ok(i) => {
                self.result = Some(i);
                self.source = Some(p.to_path_buf());
                self.saved = None;
                self.error.clear();
            }
            Err(e) => {
                self.result = None;
                self.error = tf(
                    "cv.err.open",
                    &[
                        (
                            "file",
                            &p.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default(),
                        ),
                        ("err", &e.message(german())),
                    ],
                );
            }
        }
    }

    /// Gerade umgewandeltes Theme (für den Export ohne Speichern).
    pub fn converted(&self) -> Option<&de_theme::Package> {
        self.result.as_ref().map(|r| &r.package)
    }

    /// Bild und Bericht freigeben, wenn das Fenster zugeht.
    pub fn suspend(&mut self) {
        if self.saved.is_some() {
            self.result = None;
            self.saved = None;
        }
    }
}

/// Freier Dateiname im Themes-Ordner.
fn free_path(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.detheme"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}).detheme"));
        n += 1;
    }
    p
}

fn open() {
    // Jede Datei darf gewählt werden; ob das Format passt, prüft der Import (auch am Inhalt).
    let Some(p) = rfd::FileDialog::new()
        .set_title(t("cv.pick"))
        .add_filter(t("cv.filter_all"), &["*"])
        .add_filter(
            t("cv.filter"),
            &["turtheme", "data", "yaml", "yml", "json", "bezeltheme"],
        )
        .pick_file()
    else {
        return;
    };
    crate::app::with_app(|a| {
        a.converter.import(&p);
        a.converter_push();
    });
}

/// Hintergrundvideo selbst wählen und die Datei noch einmal umwandeln.
fn pick_video() {
    let Some(src) = crate::app::with_app(|a| a.converter.source.clone()).flatten() else {
        return;
    };
    let Some(v) = rfd::FileDialog::new()
        .set_title(t("cv.pick_video"))
        .add_filter(t("cv.filter_video"), &["mp4", "webm", "mkv", "mov", "avi"])
        .add_filter(t("cv.filter_all"), &["*"])
        .set_directory(src.parent().unwrap_or(Path::new(".")))
        .pick_file()
    else {
        return;
    };
    crate::app::with_app(|a| {
        let mut x = a.converter.extras.clone();
        x.video = Some(v);
        a.converter.import_with(&src, x);
        a.converter_push();
    });
}

impl Converter {
    fn set_font(&mut self, fam: &str, st: FontState) {
        match self
            .fonts
            .iter_mut()
            .find(|(f, _)| f.eq_ignore_ascii_case(fam))
        {
            Some((_, s)) => *s = st,
            None => self.fonts.push((fam.to_string(), st)),
        }
    }

    /// Schriften, die gerade gesucht werden sollen (und als gesucht markiert).
    fn to_search(&self) -> Vec<String> {
        self.fonts
            .iter()
            .filter(|(_, s)| *s == FontState::Searching)
            .map(|(f, _)| f.clone())
            .collect()
    }
}

/// Nicht installierte Schriften im Internet suchen (Fontsource, nur frei lizenzierte), im
/// Hintergrund. Gefundene kommen in den Zwischenspeicher und die Datei wird neu umgewandelt.
fn search_fonts(src: PathBuf, families: Vec<String>) {
    let Some(cache) = font_cache() else {
        return;
    };
    std::thread::spawn(move || {
        type Res = (
            Result<Option<de_ui::webfonts::Found>, String>,
            Option<de_ui::webfonts::Dafont>,
        );
        let found: Vec<(String, Res)> = families
            .into_iter()
            .map(|f| {
                let r = de_ui::webfonts::fetch(&f, &cache);
                // Nicht frei zu laden: Seite auf dafont nachschlagen (laden muss man dort selbst).
                let d = match &r {
                    Ok(Some(_)) => None,
                    _ => de_ui::webfonts::dafont(&f).ok().flatten(),
                };
                (f, (r, d))
            })
            .collect();
        crate::app::post(move |a| {
            // Inzwischen eine andere Datei geöffnet oder verworfen: nichts tun.
            if a.converter.source.as_deref() != Some(src.as_path()) || a.converter.result.is_none()
            {
                return;
            }
            let mut x = a.converter.extras.clone();
            let mut any = false;
            for (fam, (r, d)) in found {
                if let (false, Some(d)) = (matches!(r, Ok(Some(_))), d) {
                    a.converter
                        .set_font(&fam, FontState::Dafont(d.page, d.license));
                    continue;
                }
                match r {
                    Ok(Some(f)) => {
                        for p in f.files {
                            if !x.fonts.contains(&p) {
                                x.fonts.push(p);
                            }
                        }
                        a.converter.set_font(&fam, FontState::Web(f.license));
                        any = true;
                    }
                    Ok(None) => a
                        .converter
                        .set_font(&fam, FontState::Missing(String::new())),
                    Err(e) => a.converter.set_font(&fam, FontState::Missing(e)),
                }
            }
            if any {
                a.converter.import_with(&src, x);
            }
            a.converter_push();
        });
    });
}

fn is_zip(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// ZIP ließ sich nicht verwenden: in der Fehlerzeile des Konverters zeigen.
fn zip_error(e: &str) {
    let msg = tf("cv.font.zip_error", &[("error", e)]);
    crate::app::with_app(|a| {
        a.converter.error = msg;
        a.converter_push();
    });
}

/// Schriftseite (dafont) im Browser öffnen. Nur Adressen von dafont.com.
fn open_font_page(url: slint::SharedString) {
    if url.starts_with("https://www.dafont.com/") {
        crate::app::help::open_external(&url);
    }
}

/// Datei für eine bestimmte Schrift wählen (auch wenn sie anders heißt) und neu umwandeln.
fn pick_font(family: slint::SharedString) {
    let family = family.to_string();
    let Some(src) = crate::app::with_app(|a| a.converter.source.clone()).flatten() else {
        return;
    };
    let Some(file) = rfd::FileDialog::new()
        .set_title(tf("cv.pick_font_for", &[("font", &family)]))
        .add_filter(t("cv.filter_fonts"), &["ttf", "otf", "ttc", "zip"])
        .add_filter(t("cv.filter_all"), &["*"])
        .set_directory(src.parent().unwrap_or(Path::new(".")))
        .pick_file()
    else {
        return;
    };
    // ZIP (z. B. von dafont): Schriften auspacken, die passende nehmen, die anderen (fett …)
    // stehen auch bereit.
    let mut more = Vec::new();
    let file = if is_zip(&file) {
        let Some(cache) = font_cache() else {
            return;
        };
        match de_ui::webfonts::unpack_zip(&file, &cache) {
            Ok(files) => match de_ui::webfonts::best_for(&family, &files) {
                Some(best) => {
                    more = files;
                    best
                }
                None => {
                    zip_error(&t("cv.font.zip_empty"));
                    return;
                }
            },
            Err(e) => {
                zip_error(&e);
                return;
            }
        }
    } else {
        file
    };
    crate::app::with_app(|a| {
        let mut x = a.converter.extras.clone();
        for f in more {
            if !x.fonts.contains(&f) {
                x.fonts.push(f);
            }
        }
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        x.font_for.insert(family.clone(), file);
        a.converter.import_with(&src, x);
        a.converter.set_font(&family, FontState::File(name));
        a.converter_push();
    });
}

/// Fehlende Schriften selbst wählen (z. B. aus dem Download des Themes) und neu umwandeln.
/// Sie werden ins Theme gepackt.
fn pick_fonts() {
    let Some(src) = crate::app::with_app(|a| a.converter.source.clone()).flatten() else {
        return;
    };
    let Some(files) = rfd::FileDialog::new()
        .set_title(t("cv.pick_fonts"))
        .add_filter(t("cv.filter_fonts"), &["ttf", "otf", "ttc", "zip"])
        .add_filter(t("cv.filter_all"), &["*"])
        .set_directory(src.parent().unwrap_or(Path::new(".")))
        .pick_files()
    else {
        return;
    };
    let cache = font_cache();
    let mut all = Vec::new();
    for f in files {
        if is_zip(&f) {
            match cache.as_ref().map(|c| de_ui::webfonts::unpack_zip(&f, c)) {
                Some(Ok(v)) => all.extend(v),
                Some(Err(e)) => zip_error(&e),
                None => {}
            }
        } else {
            all.push(f);
        }
    }
    crate::app::with_app(|a| {
        let mut x = a.converter.extras.clone();
        for f in all {
            if !x.fonts.contains(&f) {
                x.fonts.push(f);
            }
        }
        a.converter.import_with(&src, x);
        a.converter_push();
    });
}

/// Ergebnis speichern (einmal) und in die Bibliothek aufnehmen. Gibt die Bibliotheks-Nummer.
fn store() -> Option<u64> {
    crate::app::with_app(|a| {
        let r = a.converter.result.as_ref()?;
        let path = match &a.converter.saved {
            Some(p) => p.clone(),
            None => {
                let dir = themes_dir()?;
                let _ = std::fs::create_dir_all(&dir);
                let path = free_path(&dir, &file_stem_for(&r.package.theme.meta.name));
                let img = de_theme::Renderer::new(r.package.clone(), german())
                    .render(&Default::default(), &de_theme::clock::now());
                let png = de_theme::preview_png(&img);
                if let Err(e) = r.package.save_with_preview(&path, Some(&png)) {
                    a.converter.error = tf("ed.err.save", &[("err", &e.to_string())]);
                    a.converter_push();
                    return None;
                }
                a.converter.saved = Some(path.clone());
                path
            }
        };
        let id = a.add_to_library(&path);
        a.converter_push();
        id
    })
    .flatten()
}

fn save() {
    if store().is_some() {
        crate::app::with_app(|a| a.show_toast(t("cv.saved_toast")));
    }
}

fn show() {
    if let Some(id) = store() {
        crate::app::with_app(|a| {
            a.select_tile(id);
            a.show_now();
        });
    }
}

fn edit() {
    if !crate::editor::confirm_discard() {
        return;
    }
    if store().is_none() {
        return;
    }
    crate::app::with_app(|a| {
        let Some(path) = a.converter.saved.clone() else {
            return;
        };
        let w = a.window.as_ref().map(|w| w.clone_strong());
        match a.editor.open(&path, w.as_ref()) {
            Ok(()) => {
                if let Some(w) = &w {
                    w.set_tab(4);
                }
            }
            Err(e) => a.show_toast(tf("ed.err.open", &[("err", &e)])),
        }
    });
}

/// Format zur Endung der gewählten Datei (der Dialog hängt die Endung des Dateityps an).
fn format_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let ext = if ext == "yml" {
        "yaml".to_string()
    } else {
        ext
    };
    FORMATS.iter().find(|f| f.2 == ext).map(|f| f.0)
}

/// In ein Format exportieren. Ordner-Formate: Ordner mit dem Dateinamen ohne Endung.
fn export_to(
    key: &str,
    pkg: &de_theme::Package,
    path: &Path,
) -> Result<(PathBuf, de_convert::Report), de_convert::ConvertError> {
    let io = |e: std::io::Error| de_convert::ConvertError::Io(e.to_string());
    match key {
        "turzx" => de_convert::export_turzx(pkg, path).map(|r| (path.to_path_buf(), r)),
        "bezel" => de_convert::export_bezel(pkg, path).map(|r| (path.to_path_buf(), r)),
        "turing" | "libre" => {
            let dir = path.with_extension("");
            let r = if key == "turing" {
                de_convert::export_turing(pkg, &dir)
            } else {
                de_convert::export_libre_panel(pkg, &dir)
            };
            r.map(|r| (dir, r))
        }
        "detheme" => {
            let img = de_theme::Renderer::new(pkg.clone(), german())
                .render(&Default::default(), &de_theme::clock::now());
            pkg.save_with_preview(path, Some(&de_theme::preview_png(&img)))
                .map_err(|e| io(std::io::Error::other(e.to_string())))?;
            Ok((path.to_path_buf(), de_convert::Report::default()))
        }
        _ => Err(de_convert::ConvertError::Unknown),
    }
}

/// „Exportieren …“: Windows-Dialog „Speichern unter“, das Format wählt man unten bei „Dateityp“.
fn export() {
    let Some((pkg, name, last)) = crate::app::with_app(|a| {
        let (pkg, name) = a.export_source()?;
        Some((pkg, name, a.converter.last_format.clone()))
    })
    .flatten() else {
        crate::app::with_app(|a| a.show_toast(t("cv.export_none")));
        return;
    };
    // Zuletzt benutztes Format zuerst (der Dialog nimmt den ersten Dateityp vor).
    let mut order: Vec<&(&str, &str, &str)> = FORMATS.iter().collect();
    if let Some(i) = order.iter().position(|f| f.0 == last) {
        let f = order.remove(i);
        order.insert(0, f);
    }
    let mut d = rfd::FileDialog::new()
        .set_title(t("cv.export_pick"))
        .set_file_name(file_stem_for(&name));
    for f in &order {
        d = d.add_filter(t(f.1), &[f.2]);
    }
    let Some(path) = d.save_file() else {
        return;
    };
    let Some(key) = format_of(&path) else {
        crate::app::with_app(|a| a.show_toast(t("cv.export_unknown")));
        return;
    };
    crate::app::with_app(|a| a.converter.last_format = key.to_string());
    let label = FORMATS
        .iter()
        .find(|f| f.0 == key)
        .map_or(String::new(), |f| t(f.1));
    let (text, failed) = match export_to(key, &pkg, &path) {
        Ok((out, _)) if key == "detheme" => (
            tf("cv.export_saved", &[("path", &out.display().to_string())]),
            false,
        ),
        Ok((out, r)) => {
            let (a, b, c) = r.counts();
            (
                tf(
                    "cv.export_done",
                    &[
                        ("target", &label),
                        ("path", &out.display().to_string()),
                        ("taken", &a.to_string()),
                        ("approx", &b.to_string()),
                        ("lost", &c.to_string()),
                        ("report", &r.to_text(german())),
                    ],
                ),
                false,
            )
        }
        Err(e) => (
            tf(
                "cv.err.export",
                &[("target", &label), ("err", &e.message(german()))],
            ),
            true,
        ),
    };
    rfd::MessageDialog::new()
        .set_title("Display Engine")
        .set_description(text)
        .set_level(if failed {
            rfd::MessageLevel::Warning
        } else {
            rfd::MessageLevel::Info
        })
        .show();
}

fn choose(i: i32) {
    crate::app::with_app(|a| {
        if let Some((k, _)) = a.export_choices().get(i.max(0) as usize) {
            a.converter.export_pick = k.clone();
        }
        a.converter_push();
    });
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<Cv>();
    g.on_open(open);
    g.on_save(save);
    g.on_show(show);
    g.on_edit(edit);
    g.on_export(export);
    g.on_export_choose(choose);
    g.on_pick_video(pick_video);
    g.on_pick_fonts(pick_fonts);
    g.on_pick_font(pick_font);
    g.on_open_font_page(open_font_page);
    g.on_opened(|| {
        crate::app::with_app(|a| a.converter_push());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_follows_the_chosen_file_type() {
        assert_eq!(format_of(Path::new("C:/x/Neon.turtheme")), Some("turzx"));
        assert_eq!(format_of(Path::new("C:/x/Neon.BEZELTHEME")), Some("bezel"));
        assert_eq!(format_of(Path::new("C:/x/Neon.yml")), Some("turing"));
        assert_eq!(format_of(Path::new("C:/x/Neon.json")), Some("libre"));
        assert_eq!(format_of(Path::new("C:/x/Neon.detheme")), Some("detheme"));
        assert_eq!(format_of(Path::new("C:/x/Neon")), None);
        // Jede Endung genau einmal, sonst wäre die Zuordnung mehrdeutig.
        let mut e: Vec<&str> = FORMATS.iter().map(|f| f.2).collect();
        e.sort();
        e.dedup();
        assert_eq!(e.len(), FORMATS.len());
    }
}
