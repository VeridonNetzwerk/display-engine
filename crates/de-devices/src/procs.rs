// SPDX-License-Identifier: GPL-3.0-or-later
//! Detects running manufacturer apps that exclusively occupy a display.

/// Names of running processes that look like a manufacturer app.
pub fn vendor_apps_running() -> Vec<String> {
    process_names()
        .into_iter()
        .filter(|n| is_vendor_app(n))
        .collect()
}

/// TURZX-App, L-Connect (Lian Li), iCUE (Corsair) as well as `TRCC.exe` and `USBLCDNEW.exe` (names
/// according to thermalright-trcc-linux).
fn is_vendor_app(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("turzx")
        || n.starts_with("l-connect")
        || matches!(n.as_str(), "trcc.exe" | "usblcdnew.exe" | "icue.exe")
}

#[cfg(windows)]
fn process_names() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut names = Vec::new();
    // SAFETY: Snapshot handle is closed; structure has the correct size.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            names.push(String::from_utf16_lossy(&e.szExeFile[..len]));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    names
}

#[cfg(not(windows))]
fn process_names() -> Vec<String> {
    Vec::new()
}
