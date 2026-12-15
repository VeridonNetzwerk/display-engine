// SPDX-License-Identifier: GPL-3.0-or-later
//! Dateien gelöschter Bibliothekseinträge in den Papierkorb legen (Windows-Shell, wie beim
//! Löschen im Explorer). Auf Laufwerken ohne Papierkorb (z. B. Netzlaufwerke) löscht Windows
//! dabei endgültig.

use std::path::Path;

/// `true`, wenn die Datei danach nicht mehr da ist.
#[cfg(windows)]
pub(super) fn to_recycle_bin(p: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    use windows::core::PCWSTR;
    // Liste von Pfaden, jeder mit Null, am Ende eine zweite Null.
    let mut from: Vec<u16> = p.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_NOERRORUI.0) as u16,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    r == 0 && !op.fAnyOperationsAborted.as_bool() && !p.exists()
}

#[cfg(not(windows))]
pub(super) fn to_recycle_bin(p: &Path) -> bool {
    std::fs::remove_file(p).is_ok()
}

#[cfg(test)]
mod tests {
    /// Legt eine leere Datei aus dem Temp-Ordner in den Papierkorb; nur von Hand.
    #[test]
    #[ignore = "legt eine Datei in den Papierkorb"]
    fn temp_file_goes_to_recycle_bin() {
        let p = std::env::temp_dir().join("display-engine-papierkorb-test.txt");
        std::fs::write(&p, b"").unwrap();
        assert!(super::to_recycle_bin(&p));
        assert!(!p.exists());
    }
}
