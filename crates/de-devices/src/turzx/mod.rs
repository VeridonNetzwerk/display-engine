// SPDX-License-Identifier: GPL-3.0-or-later
//! Treiber für TURZX-USB-Displays (VID 0x1CBE).

mod display;
pub mod encode;
pub mod protocol;

pub use display::TurzxDisplay;
#[cfg(windows)]
mod wic;
