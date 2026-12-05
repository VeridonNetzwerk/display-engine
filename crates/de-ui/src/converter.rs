// SPDX-License-Identifier: GPL-3.0-or-later
//! Konverter-Seite: fremdes Theme öffnen, Bericht zeigen, als `.detheme` speichern,
//! anzeigen oder im Editor öffnen. Export als Turing-Theme.

use crate::editor::{file_stem_for, themes_dir};
use crate::{AppWindow, Cv, CvEntry};
use de_convert::{Imported, Status};
use de_ui::i18n::{self, Lang, t, tf};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Converter {
    result: Option<Imported>,
    /// Wohin das Ergebnis gespeichert wurde (dann nicht noch einmal speichern).
    saved: Option<PathBuf>,
    error: String,
}

fn german() -> bool {
    i18n::current() == Lang::De
}

impl Converter {
    /// Alles in die Oberfläche schreiben (auch nach einem Sprachwechsel).
    pub fn push(&self, w: &AppWindow) {
        let g = w.global::<Cv>();
        g.set_error(self.error.clone().into());
        let Some(r) = &self.result else {
            g.set_has_result(false);
            return;
        };
        let de = german();
        let t_ = &r.package.theme;
        g.set_has_result(true);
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
        match de_convert::import(p) {
            Ok(i) => {
                self.result = Some(i);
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
    let Some(p) = rfd::FileDialog::new()
        .set_title(t("cv.pick"))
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

fn export() {
    let Some((pkg, name)) = crate::app::with_app(|a| a.export_source()).flatten() else {
        crate::app::with_app(|a| a.show_toast(t("cv.export_none")));
        return;
    };
    let Some(dir) = rfd::FileDialog::new()
        .set_title(t("cv.export_pick"))
        .pick_folder()
    else {
        return;
    };
    let out = dir.join(file_stem_for(&name));
    match de_convert::export_turing(&pkg, &out) {
        Ok(r) => {
            let (a, b, c) = r.counts();
            rfd::MessageDialog::new()
                .set_title("Display Engine")
                .set_description(tf(
                    "cv.export_done",
                    &[
                        ("path", &out.display().to_string()),
                        ("taken", &a.to_string()),
                        ("approx", &b.to_string()),
                        ("lost", &c.to_string()),
                        ("report", &r.to_text(german())),
                    ],
                ))
                .set_level(rfd::MessageLevel::Info)
                .show();
        }
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("Display Engine")
                .set_description(tf("cv.err.export", &[("err", &e.message(german()))]))
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
    }
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<Cv>();
    g.on_open(open);
    g.on_save(save);
    g.on_show(show);
    g.on_edit(edit);
    g.on_export_turing(export);
}
