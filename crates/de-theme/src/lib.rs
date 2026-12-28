// SPDX-License-Identifier: GPL-3.0-or-later
//! Custom theme format `.detheme`: a ZIP containing `theme.json`, `assets/` and `preview.png`.
//!
//! The format is pure data. There are no scripts and no paths outside the theme. The JSON schema is
//! located in `docs/formats/detheme-1.schema.json`.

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
