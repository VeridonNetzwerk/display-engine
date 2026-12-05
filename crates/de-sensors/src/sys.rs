// SPDX-License-Identifier: GPL-3.0-or-later
//! RAM, Laufzeit und Laufwerke über einfache Windows-Funktionen.

use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::core::HSTRING;

/// (belegt, gesamt) in Bytes.
pub fn memory() -> Option<(u64, u64)> {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some((m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys))
}

pub fn uptime_secs() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// Feste Laufwerke (keine Netz-, CD- oder Wechsellaufwerke), z. B. `['C', 'D']`.
pub fn drives() -> Vec<char> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| (b'A' + i) as char)
        .filter(|d| {
            // DRIVE_FIXED = 3
            unsafe { GetDriveTypeW(&HSTRING::from(format!("{d}:\\"))) == 3 }
        })
        .collect()
}

/// (frei, gesamt) in Bytes.
pub fn disk(d: char) -> Option<(u64, u64)> {
    let mut free = 0u64;
    let mut total = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(format!("{d}:\\")),
            None,
            Some(&mut total),
            Some(&mut free),
        )
    }
    .ok()?;
    Some((free, total))
}
