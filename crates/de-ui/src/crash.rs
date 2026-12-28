// SPDX-License-Identifier: GPL-3.0-or-later
//! Crash log: if the program crashes, what happened is then written to `crash.log` in the settings
//! folder. The file stays on the computer and is never sent anywhere. Hard crashes in third-party
//! libraries (e.g. graphics or video drivers) are not visible via this route.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Older entries are dropped once the file grows larger.
const LIMIT: u64 = 256 * 1024;

pub fn file(dir: &Path) -> PathBuf {
    dir.join("crash").with_extension("log")
}

/// Appends every panic to `crash.log` and then calls the previous handler.
pub fn install(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let entry = format!(
            "---- {} · Display Engine {} ----\nThread: {}\n{info}\n{}\n\n",
            chrono::Local::now().format("%d.%m.%Y %H:%M:%S"),
            env!("CARGO_PKG_VERSION"),
            thread.name().unwrap_or("without name"),
            std::backtrace::Backtrace::force_capture(),
        );
        let _ = append(&dir, &entry);
        previous(info);
    }));
}

fn append(dir: &Path, entry: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = file(dir);
    let fresh = std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT);
    std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!fresh)
        .truncate(fresh)
        .open(path)?
        .write_all(entry.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_appended_and_old_ones_dropped() {
        let dir = std::env::temp_dir().join(format!("de-crash-{}", std::process::id()));
        append(&dir, "eins\n").unwrap();
        append(&dir, "zwei\n").unwrap();
        assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), "eins\nzwei\n");
        append(&dir, &"x".repeat(LIMIT as usize)).unwrap();
        append(&dir, "neu\n").unwrap();
        assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), "neu\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
