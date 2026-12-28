// SPDX-License-Identifier: GPL-3.0-or-later
//! Driver for TURZX-USB displays (VID 0x1CBE).

mod display;
pub mod encode;
pub mod protocol;

pub use display::TurzxDisplay;
#[cfg(windows)]
mod wic;
