// SPDX-License-Identifier: GPL-3.0-or-later
//! Commands to the running program via the Named Pipe (see `de_core::ipc`).
//!
//! `de.exe` itself runs without admin rights. If the program is not yet running, a
//! controlling command starts it in the notification area (then Windows asks once via UAC).

use crate::cli::{OnOff, ProfileCmd};
use crate::errors::{AppError, AppResult};
use de_core::ipc::{IpcError, Request, Response};
use std::time::Duration;

const NOT_RUNNING: &str = "Display Engine läuft nicht. Starten mit „de open“.";

fn send(req: Request, start: bool) -> AppResult<Response> {
    match de_core::ipc::send(&req, Duration::from_millis(300)) {
        Ok(r) => Ok(r),
        Err(IpcError::NotRunning) if start => {
            launch()?;
            de_core::ipc::send(&req, Duration::from_secs(20)).map_err(|e| match e {
                IpcError::NotRunning => AppError::Runtime(
                    "Display Engine wurde gestartet, antwortet aber nicht.".into(),
                ),
                other => AppError::Runtime(other.to_string()),
            })
        }
        Err(IpcError::NotRunning) => Err(AppError::Runtime(NOT_RUNNING.into())),
        Err(e) => Err(AppError::Runtime(e.to_string())),
    }
}

fn finish(r: Response, json: bool) -> AppResult<()> {
    if !r.ok {
        return Err(AppError::Runtime(r.text));
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&r.data).unwrap_or_default()
        );
    } else {
        println!("{}", r.text);
    }
    Ok(())
}

/// Starts `display-engine.exe` from the same folder in the notification area.
#[cfg(windows)]
fn launch() -> AppResult<()> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("display-engine.exe")))
        .filter(|p| p.is_file())
        .ok_or_else(|| {
            AppError::Runtime(format!(
                "{NOT_RUNNING} (display-engine.exe liegt nicht neben de.exe)"
            ))
        })?;
    // ShellExecute instead of Command: only this way does Windows ask for admin rights when the
    // program requires them. SAFETY: All pointers point to valid, null-terminated strings.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(exe.as_os_str()),
            w!("--tray"),
            None,
            SW_SHOWNORMAL,
        )
    };
    if r.0 as isize <= 32 {
        return Err(AppError::Runtime(
            "Display Engine ließ sich nicht starten (abgelehnt oder Fehler).".into(),
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn launch() -> AppResult<()> {
    Err(AppError::Runtime(NOT_RUNNING.into()))
}

pub fn status(json: bool) -> AppResult<()> {
    finish(send(Request::Status, false)?, json)
}

pub fn library(json: bool) -> AppResult<()> {
    finish(send(Request::Library, false)?, json)
}

pub fn put(item: String, on: Option<String>) -> AppResult<()> {
    // File paths are valid in the program that was started elsewhere: make them absolute.
    let p = std::path::Path::new(&item);
    let item = if p.exists() {
        std::path::absolute(p)
            .map(|a| a.display().to_string())
            .unwrap_or(item)
    } else {
        item
    };
    finish(send(Request::Show { item, display: on }, true)?, false)
}

pub fn light(percent: u8, on: Option<String>) -> AppResult<()> {
    finish(
        send(
            Request::Brightness {
                percent,
                display: on,
            },
            true,
        )?,
        false,
    )
}

pub fn profile(c: ProfileCmd) -> AppResult<()> {
    let (req, json) = match c {
        ProfileCmd::List { json } => (Request::Profiles, json),
        ProfileCmd::Apply { name } => (Request::ProfileApply { name }, false),
        ProfileCmd::Save { name } => (Request::ProfileSave { name }, false),
    };
    let start = matches!(req, Request::ProfileApply { .. });
    finish(send(req, start)?, json)
}

pub fn autostart(state: Option<OnOff>) -> AppResult<()> {
    let enable = state.map(|s| matches!(s, OnOff::On));
    finish(
        send(Request::Autostart { enable }, enable.is_some())?,
        false,
    )
}

pub fn open(page: Option<String>) -> AppResult<()> {
    finish(send(Request::Open { page }, true)?, false)
}
