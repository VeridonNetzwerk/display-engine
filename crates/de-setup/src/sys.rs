// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows-Aufrufe des Installers: Registrierung, bekannte Ordner, Verknüpfungen, laufende
//! Prozesse, Links öffnen.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW,
    RegSetValueExW,
};
use windows::Win32::System::Threading::{
    EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, SetEvent, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_LocalAppData, FOLDERID_ProgramFiles, FOLDERID_PublicDesktop,
    FOLDERID_RoamingAppData, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW,
    ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR, w};

/// Bereich der Registrierung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    /// `HKEY_LOCAL_MACHINE` (für alle Nutzer, braucht Adminrechte).
    Machine,
    /// `HKEY_CURRENT_USER` (Testumgebung).
    User,
}

fn root(h: Hive) -> HKEY {
    match h {
        Hive::Machine => HKEY_LOCAL_MACHINE,
        Hive::User => HKEY_CURRENT_USER,
    }
}

/// Wert für [`reg_write`].
pub enum Val<'a> {
    Str(&'a str),
    Dword(u32),
}

/// Legt den Schlüssel an und schreibt die Werte.
pub fn reg_write(hive: Hive, key: &str, values: &[(&str, Val)]) -> Result<(), String> {
    // SAFETY: Gültige Zeichenketten und Puffer; der Schlüssel wird wieder geschlossen.
    unsafe {
        let mut hk = HKEY::default();
        let r = RegCreateKeyExW(
            root(hive),
            &HSTRING::from(key),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hk,
            None,
        );
        if r != ERROR_SUCCESS {
            return Err(format!("Registrierung {key}: Fehler {}", r.0));
        }
        let mut res = Ok(());
        for (name, v) in values {
            let r = match v {
                Val::Str(s) => {
                    let mut wide: Vec<u16> = s.encode_utf16().collect();
                    wide.push(0);
                    let bytes =
                        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                    RegSetValueExW(hk, &HSTRING::from(*name), None, REG_SZ, Some(bytes))
                }
                Val::Dword(d) => RegSetValueExW(
                    hk,
                    &HSTRING::from(*name),
                    None,
                    REG_DWORD,
                    Some(&d.to_le_bytes()),
                ),
            };
            if r != ERROR_SUCCESS {
                res = Err(format!("Registrierung {key}\\{name}: Fehler {}", r.0));
                break;
            }
        }
        let _ = RegCloseKey(hk);
        res
    }
}

/// Liest einen Text-Wert. `None`, wenn Schlüssel oder Wert fehlen.
pub fn reg_read(hive: Hive, key: &str, name: &str) -> Option<String> {
    // SAFETY: Erst Größe abfragen, dann in einen passenden Puffer lesen.
    unsafe {
        let (k, n) = (HSTRING::from(key), HSTRING::from(name));
        let mut size = 0u32;
        if RegGetValueW(
            root(hive),
            &k,
            &n,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let mut buf = vec![0u16; size as usize / 2 + 1];
        if RegGetValueW(
            root(hive),
            &k,
            &n,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// Löscht einen Schlüssel samt Inhalt. Fehlt er, ist das kein Fehler.
pub fn reg_delete(hive: Hive, key: &str) -> Result<(), String> {
    // SAFETY: Einfacher Aufruf mit gültiger Zeichenkette.
    let r = unsafe { RegDeleteTreeW(root(hive), &HSTRING::from(key)) };
    if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("Registrierung {key} löschen: Fehler {}", r.0))
    }
}

/// Bekannte Ordner von Windows.
#[derive(Debug, Clone, Copy)]
pub enum Folder {
    ProgramFiles,
    PublicDesktop,
    CommonPrograms,
    RoamingAppData,
    LocalAppData,
}

pub fn folder(f: Folder) -> Option<PathBuf> {
    let id: &GUID = match f {
        Folder::ProgramFiles => &FOLDERID_ProgramFiles,
        Folder::PublicDesktop => &FOLDERID_PublicDesktop,
        Folder::CommonPrograms => &FOLDERID_CommonPrograms,
        Folder::RoamingAppData => &FOLDERID_RoamingAppData,
        Folder::LocalAppData => &FOLDERID_LocalAppData,
    };
    // SAFETY: Der zurückgegebene Puffer wird mit CoTaskMemFree freigegeben.
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// COM für diesen Thread (für Verknüpfungen). Mehrfacher Aufruf ist harmlos.
pub fn com_init() {
    // SAFETY: Ohne Zeiger; ein zweiter Aufruf liefert nur S_FALSE.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

/// Legt eine Verknüpfung `lnk` auf `target` an (ersetzt eine vorhandene).
pub fn shortcut(lnk: &Path, target: &Path, description: &str) -> Result<(), String> {
    com_init();
    let err = |e: windows::core::Error| format!("Verknüpfung {}: {e}", lnk.display());
    // SAFETY: COM-Aufrufe mit gültigen Zeichenketten; die Objekte geben sich selbst frei.
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(err)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))
            .map_err(err)?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))
                .map_err(err)?;
        }
        link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)
            .map_err(err)?;
        link.SetDescription(&HSTRING::from(description))
            .map_err(err)?;
        let file: IPersistFile = link.cast().map_err(err)?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)
            .map_err(err)?;
    }
    Ok(())
}

/// Prozesse, deren Programmdatei in `dir` liegt (außer diesem).
pub fn processes_in(dir: &Path) -> Vec<u32> {
    let me = std::process::id();
    let dir = crate::install::norm(dir);
    let mut out = Vec::new();
    // SAFETY: Schnappschuss und Handles werden geschlossen; Puffer haben feste Größen.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let pid = e.th32ProcessID;
            if pid != me
                && pid != 0
                && let Some(p) = image_path(pid)
                && p.parent().map(crate::install::norm).as_deref() == Some(dir.as_str())
            {
                out.push(pid);
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn image_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: Handle wird geschlossen; Puffer mit Länge.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(
            &buf[..len as usize],
        )))
    }
}

/// Bittet ein laufendes Display Engine, sich zu beenden (siehe `single.rs` der App).
pub fn ask_app_to_quit() {
    // SAFETY: Ereignis öffnen, setzen, schließen.
    unsafe {
        if let Ok(h) = OpenEventW(
            EVENT_MODIFY_STATE,
            false,
            w!("Local\\DisplayEngine.Beenden"),
        ) {
            let _ = SetEvent(h);
            let _ = CloseHandle(h);
        }
    }
}

/// Wartet, bis die Prozesse beendet sind. Gibt die zurück, die noch laufen.
pub fn wait_exit(pids: &[u32], timeout: Duration) -> Vec<u32> {
    let end = Instant::now() + timeout;
    let mut left = Vec::new();
    for &pid in pids {
        // SAFETY: Handle wird geschlossen.
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
                continue; // schon beendet
            };
            let ms = end.saturating_duration_since(Instant::now()).as_millis() as u32;
            if WaitForSingleObject(h, ms).0 != 0 {
                left.push(pid);
            }
            let _ = CloseHandle(h);
        }
    }
    left
}

/// Beendet Prozesse hart (nur nach Rückfrage und wenn sauberes Beenden nicht klappte).
pub fn terminate(pids: &[u32]) {
    for &pid in pids {
        // SAFETY: Handle wird geschlossen.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                let _ = TerminateProcess(h, 1);
                let _ = WaitForSingleObject(h, 5000);
                let _ = CloseHandle(h);
            }
        }
    }
}

/// Öffnet einen Link im Standardbrowser.
pub fn open_url(url: &str) {
    // SAFETY: Einfacher Shell-Aufruf mit gültigen Zeichenketten.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Ist die Windows-Oberfläche auf Deutsch?
pub fn ui_is_german() -> bool {
    // SAFETY: Ohne Argumente.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x07
}

/// Löscht `exe` (das laufende Programm) und danach den Ordner, wenn er leer ist. Läuft nach dem
/// Ende dieses Prozesses in einer unsichtbaren Eingabeaufforderung.
pub fn delete_self_later(exe: &Path, dir: &Path) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let sys = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let cmd = Path::new(&sys).join("System32").join("cmd.exe");
    let ping = Path::new(&sys).join("System32").join("PING.EXE");
    let _ = std::process::Command::new(cmd)
        .raw_arg(format!(
            "/d /c \"\"{}\" -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"\"",
            ping.display(),
            exe.display(),
            dir.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Liest einen DWORD-Wert. `None`, wenn Schlüssel oder Wert fehlen.
pub fn reg_read_dword(hive: Hive, key: &str, name: &str) -> Option<u32> {
    use windows::Win32::System::Registry::RRF_RT_REG_DWORD;
    // SAFETY: Puffer mit fester Größe 4.
    unsafe {
        let mut v = 0u32;
        let mut size = 4u32;
        (RegGetValueW(
            root(hive),
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        ) == ERROR_SUCCESS)
            .then_some(v)
    }
}

/// Dunkles Schema für Apps in den Windows-Einstellungen?
pub fn system_dark() -> bool {
    reg_read_dword(
        Hive::User,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    ) == Some(0)
}

/// Abgerundete Ecken für das rahmenlose Fenster (Windows 11; älteres Windows ignoriert es).
pub fn round_corners(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    // SAFETY: Gültiges Fensterhandle, Wert mit passender Größe.
    unsafe {
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            HWND(hwnd as *mut _),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}
