// SPDX-License-Identifier: GPL-3.0-or-later
//! Error with exit code: 2 = usage error, 1 = runtime error.

use std::fmt;

#[derive(Debug)]
pub enum AppError {
    /// Incorrect input by the user (exit code 2).
    Usage(String),
    /// Something went wrong during execution (exit code 1).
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
