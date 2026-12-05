// SPDX-License-Identifier: GPL-3.0-or-later
//! Fehler mit Exit-Code: 2 = Bedienfehler, 1 = Laufzeitfehler.

use std::fmt;

#[derive(Debug)]
pub enum AppError {
    /// Falsche Eingabe des Nutzers (Exit-Code 2).
    Usage(String),
    /// Etwas ist beim Ausführen schiefgegangen (Exit-Code 1).
    Runtime(String),
}

impl AppError {
    pub fn exit_code(&self) -> i32 {
        match self {
            AppError::Usage(_) => 2,
            AppError::Runtime(_) => 1,
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::Usage(m) | AppError::Runtime(m) => f.write_str(m),
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;
