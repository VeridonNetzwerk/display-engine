// SPDX-License-Identifier: GPL-3.0-or-later
//! Fork themes: create your own version of a theme, customize it in the editor and share it. The
//! copy remembers its source (`meta.fork_of`); "Discover" then shows it as "Fork of …".

use super::discover::themes_dir;
use super::*;
use de_theme::model::ForkOf;
use std::path::Path;

/// Characters that Windows does not allow in file names are dropped.
fn file_safe(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()
        })
        .collect();
    let s = s.trim().trim_end_matches('.').trim();
    if s.is_empty() {
        "Theme".into()
    } else {
        s.chars().take(80).collect()
    }
}

/// Free file name `<name>.detheme`, otherwise `<name> 2.detheme`, `<name> 3.detheme`, …
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(format!("{name}.detheme"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{name} {n}.detheme")))
        .find(|p| !p.exists())
        .expect("infinitely many names")
}

impl App {
    /// Fork the selected theme of the library. If it came from "Discover", the theme there becomes
    /// the source.
    pub fn fork_selected(&mut self) {
        let Some(item) = self.selected.and_then(|id| self.library.get(id)) else {
            return;
        };
        if item.kind != Kind::Theme {
            return;
        }
        let (lib, path) = (item.id, item.path.clone());
        let parent = self
            .discover_id_of(lib)
            .and_then(|id| self.discover_entry(&id))
            .map(|e| ForkOf {
                id: e.id,
                name: e.title,
                author: e.author,
            });
        self.fork_path(&path, parent);
    }

    /// Create a fork of `src`, add it to the library and open it in the editor.
    pub(super) fn fork_path(&mut self, src: &Path, parent: Option<ForkOf>) {
        let Some(dir) = self.dir.as_ref().map(|d| themes_dir(d)) else {
            return;
        };
        let name = parent
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| {
                de_theme::Package::load_theme_only(src)
                    .ok()
                    .map(|t| t.meta.name)
            })
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| {
                src.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let name = format!("{} ({})", name.trim(), t("fork.suffix"));
        let _ = std::fs::create_dir_all(&dir);
        let dst = free_path(&dir, &file_safe(&name));
        if let Err(e) = de_theme::fork(src, &dst, &name, parent) {
            self.show_toast(tf("fork.err", &[("0", &e.to_string())]));
            return;
        }
        let Some(lib) = self.library.add(&dst) else {
            return;
        };
        self.theme_meta.borrow_mut().clear();
        self.schedule_save();
        self.rebuild_tiles();
        if let Some(w) = &self.window {
            w.set_tab(0);
        }
        self.select_tile(lib);
        self.edit_selected();
        self.show_toast(tf("fork.done", &[("0", &name)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe_and_free() {
        assert_eq!(file_safe("Neon: Rot/Blau? (Fork)"), "Neon RotBlau (Fork)");
        assert_eq!(file_safe(" ... "), "Theme");
        let d = std::env::temp_dir().join(format!("de-forkname-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = free_path(&d, "X");
        std::fs::write(&a, b"").unwrap();
        let b = free_path(&d, "X");
        assert_eq!(b.file_name().unwrap(), "X 2.detheme");
        let _ = std::fs::remove_file(&a);
    }
}
