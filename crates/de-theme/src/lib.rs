// SPDX-License-Identifier: GPL-3.0-or-later
//! Eigenes Theme-Format `.detheme`: ein ZIP mit `theme.json`, `assets/` und `preview.png`.
//!
//! Das Format ist reine Daten. Es gibt keine Skripte und keine Pfade außerhalb des Themes.
//! Das JSON-Schema liegt in `docs/formats/detheme-1.schema.json`.

pub mod anim;
pub mod arrange;
pub mod clock;
pub mod edit;
pub mod font;
pub mod gdi;
pub mod mesh;
pub mod model;
pub mod package;
pub mod render;

pub use model::{Layer, Theme};
pub use package::{Package, ThemeError, fork, preview_png, read_preview};
pub use render::Renderer;
