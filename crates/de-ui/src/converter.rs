// SPDX-License-Identifier: GPL-3.0-or-later
//! Konverter-Seite: fremdes Theme öffnen, Bericht zeigen, als `.detheme` speichern,
//! anzeigen oder im Editor öffnen. Export in ein oder mehrere fremde Formate.

use crate::editor::{file_stem_for, themes_dir};
use crate::{AppWindow, Cv, CvEntry, CvTarget};
use de_convert::{Imported, Status};
use de_ui::i18n::{self, Lang, t, tf};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::path::{Path, PathBuf};

/// Zielformate für den Export: Schlüssel, Name, ob es schon geht.
const TARGETS: &[(&str, &str, bool)] = &[
    ("turing", "turing-smart-screen (theme.yaml)", true),
    ("turzx", "TURZX (.turtheme)", true),
    ("libre", "libre-panel (theme.json)", true),
    ("bezel", "Bezel (.bezeltheme)", true),
];

#[derive(Default)]
pub struct Converter {
    /// Abgewählte Exportziele (Schlüssel); alles andere, was geht, ist an.
    off: std::collections::HashSet<String>,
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
        let targets: Vec<CvTarget> = TARGETS
            .iter()
            .map(|(k, name, ok)| CvTarget {
                key: (*k).into(),
                name: (*name).into(),
                hint: t(&format!("cv.target.{k}")).into(),
                available: *ok,
                checked: *ok && !self.off.contains(*k),
            })
            .collect();
        g.set_targets(ModelRc::new(VecModel::from(targets)));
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

/// In ein Zielformat exportieren; Ergebnis ist der Ordner bzw. die Datei.
fn export_one(
    key: &str,
    pkg: &de_theme::Package,
    dir: &Path,
    stem: &str,
) -> Result<(PathBuf, de_convert::Report), de_convert::ConvertError> {
    match key {
        "turing" => {
            let out = dir.join(stem);
            de_convert::export_turing(pkg, &out).map(|r| (out, r))
        }
        "turzx" => {
            let out = dir.join(format!("{stem}.turtheme"));
            de_convert::export_turzx(pkg, &out).map(|r| (out, r))
        }
        // Eigener Unterordner, damit er nicht mit dem Turing-Ordner zusammenfällt.
        "libre" => {
            let out = dir.join(format!("{stem} (libre-panel)"));
            de_convert::export_libre_panel(pkg, &out).map(|r| (out, r))
        }
        "bezel" => {
            let out = dir.join(format!("{stem}.bezeltheme"));
            de_convert::export_bezel(pkg, &out).map(|r| (out, r))
        }
        _ => Err(de_convert::ConvertError::Unknown),
    }
}

fn export() {
    let Some((pkg, name)) = crate::app::with_app(|a| a.export_source()).flatten() else {
        crate::app::with_app(|a| a.show_toast(t("cv.export_none")));
        return;
    };
    let keys: Vec<&str> = crate::app::with_app(|a| {
        TARGETS
            .iter()
            .filter(|(k, _, ok)| *ok && !a.converter.off.contains(*k))
            .map(|(k, _, _)| *k)
            .collect()
    })
    .unwrap_or_default();
    if keys.is_empty() {
        crate::app::with_app(|a| a.show_toast(t("cv.export_no_target")));
        return;
    }
    let Some(dir) = rfd::FileDialog::new()
        .set_title(t("cv.export_pick"))
        .pick_folder()
    else {
        return;
    };
    let stem = file_stem_for(&name);
    let mut text = Vec::new();
    let mut failed = false;
    for k in keys {
        let label = TARGETS.iter().find(|t| t.0 == k).map_or(k, |t| t.1);
        match export_one(k, &pkg, &dir, &stem) {
            Ok((out, r)) => {
                let (a, b, c) = r.counts();
                text.push(tf(
                    "cv.export_done",
                    &[
                        ("target", label),
                        ("path", &out.display().to_string()),
                        ("taken", &a.to_string()),
                        ("approx", &b.to_string()),
                        ("lost", &c.to_string()),
                        ("report", &r.to_text(german())),
                    ],
                ));
            }
            Err(e) => {
                failed = true;
                text.push(tf(
                    "cv.err.export",
                    &[("target", label), ("err", &e.message(german()))],
                ));
            }
        }
    }
    rfd::MessageDialog::new()
        .set_title("Display Engine")
        .set_description(text.join("\n\n――――――――――\n\n"))
        .set_level(if failed {
            rfd::MessageLevel::Warning
        } else {
            rfd::MessageLevel::Info
        })
        .show();
}

fn set_target(i: i32, on: bool) {
    let Some((k, _, _)) = TARGETS.get(i.max(0) as usize) else {
        return;
    };
    crate::app::with_app(|a| {
        if on {
            a.converter.off.remove(*k);
        } else {
            a.converter.off.insert((*k).to_string());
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
    g.on_set_target(set_target);
}
