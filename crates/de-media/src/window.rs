// SPDX-License-Identifier: GPL-3.0-or-later
//! Programmfenster spiegeln: Inhalt eines Fensters regelmäßig abfotografieren.
//!
//! Benutzt `PrintWindow` mit `PW_RENDERFULLCONTENT` (GDI, ohne Grafikkarten-Treiber im Prozess).
//! Das Fenster darf verdeckt sein; minimiert liefert Windows keinen Inhalt, dann bleibt das
//! letzte Bild stehen. Fenster werden über Programmname und Titel wiedergefunden, weil sich
//! Fenster-Handles bei jedem Programmstart ändern.

use crate::{Frame, FrameSource, MediaError};
use image::RgbaImage;
use std::time::Duration;

/// Ein sichtbares Fenster zur Auswahl.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub handle: isize,
    pub title: String,
    /// Programmdatei ohne Pfad, z. B. `notepad.exe`.
    pub exe: String,
}

/// Woran ein Fenster wiedererkannt wird.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowMatch {
    pub exe: String,
    pub title: String,
}

impl WindowMatch {
    /// Gespeicherte Form `programm.exe|Titel`.
    pub fn parse(s: &str) -> Self {
        match s.split_once('|') {
            Some((exe, title)) => Self {
                exe: exe.into(),
                title: title.into(),
            },
            None => Self {
                exe: String::new(),
                title: s.into(),
            },
        }
    }

    pub fn to_spec(&self) -> String {
        format!("{}|{}", self.exe, self.title)
    }

    /// Bestes passendes Fenster: gleicher Titel und gleiches Programm, sonst gleiches Programm,
    /// sonst gleicher Titel.
    pub fn find<'a>(&self, list: &'a [WindowInfo]) -> Option<&'a WindowInfo> {
        let same_exe =
            |w: &&WindowInfo| !self.exe.is_empty() && w.exe.eq_ignore_ascii_case(&self.exe);
        list.iter()
            .find(|w| same_exe(w) && w.title == self.title)
            .or_else(|| list.iter().find(same_exe))
            .or_else(|| list.iter().find(|w| w.title == self.title))
    }
}

pub struct WindowSource {
    target: WindowMatch,
    handle: Option<isize>,
    interval: Duration,
    last: Option<RgbaImage>,
}

impl WindowSource {
    pub fn new(target: WindowMatch, interval: Duration) -> Self {
        Self {
            target,
            handle: None,
            interval: interval.max(crate::MIN_DELAY),
            last: None,
        }
    }
}

impl FrameSource for WindowSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        if !self.handle.is_some_and(imp::is_window) {
            self.handle = self.target.find(&list_windows()).map(|w| w.handle);
        }
        let Some(h) = self.handle else {
            return Err(MediaError::Unreadable(format!(
                "Fenster „{}“ ({}) ist nicht offen",
                self.target.title, self.target.exe
            )));
        };
        match imp::capture(h) {
            Some(img) => self.last = Some(img),
            None if self.last.is_some() => {}
            None => {
                return Err(MediaError::Unreadable(
                    "Fenster ist minimiert oder lässt sich nicht abfotografieren".into(),
                ));
            }
        }
        Ok(Frame {
            image: self.last.clone().expect("gesetzt"),
            delay: self.interval,
        })
    }
}

/// Alle sichtbaren, normalen Fenster mit Titel (ohne die von Display Engine selbst).
pub fn list_windows() -> Vec<WindowInfo> {
    imp::list()
}

/// Inhalt eines Fensters direkt über sein Handle (für Tests und Vorschauen).
pub fn capture_handle(handle: isize) -> Option<RgbaImage> {
    imp::capture(handle)
}

#[cfg(windows)]
mod imp {
    use super::WindowInfo;
    use image::RgbaImage;
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{BOOL, PWSTR};

    /// `PW_RENDERFULLCONTENT`: auch DirectX-/Browser-Inhalte (ab Windows 8.1).
    const PW_RENDERFULLCONTENT: u32 = 2;

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut _)
    }

    pub fn is_window(h: isize) -> bool {
        unsafe { IsWindow(Some(hwnd(h))).as_bool() }
    }

    fn exe_of(h: HWND) -> String {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let Ok(p) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            return String::new();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        };
        unsafe {
            let _ = CloseHandle(p);
        }
        if ok.is_err() {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        full.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_string()
    }

    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        let out = unsafe { &mut *(l.0 as *mut Vec<WindowInfo>) };
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                return true.into();
            }
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())
            {
                return true.into();
            }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return true.into();
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId() {
                return true.into();
            }
            let len = GetWindowTextLengthW(h);
            if len <= 0 {
                return true.into();
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(h, &mut buf);
            let title = String::from_utf16_lossy(&buf[..n as usize]);
            out.push(WindowInfo {
                handle: h.0 as isize,
                title,
                exe: exe_of(h),
            });
        }
        true.into()
    }

    pub fn list() -> Vec<WindowInfo> {
        let mut out: Vec<WindowInfo> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut out as *mut _ as isize));
        }
        out
    }

    /// Inhalt des Fensters (Client-Bereich) als RGBA; `None` bei minimiert oder Fehler.
    /// Erst über den Compositor (auch DirectX- und Browser-Inhalte); kommt dabei nur Schwarz,
    /// fragt Display Engine das Fenster auf dem klassischen Weg (`WM_PRINT`).
    pub fn capture(h: isize) -> Option<RgbaImage> {
        let h = hwnd(h);
        unsafe {
            if IsIconic(h).as_bool() {
                return None;
            }
            let mut r = RECT::default();
            GetClientRect(h, &mut r).ok()?;
            let (w, ht) = (r.right - r.left, r.bottom - r.top);
            if w <= 0 || ht <= 0 || w > crate::MAX_SIDE as i32 || ht > crate::MAX_SIDE as i32 {
                return None;
            }
            // PW_CLIENTONLY (1) | PW_RENDERFULLCONTENT (2)
            let mut px = print(h, w, ht, 1 | PW_RENDERFULLCONTENT);
            if px.as_ref().is_none_or(|p| all_black(p)) {
                px = print(h, w, ht, 1).or(px);
            }
            let mut px = px?;
            for p in px.as_chunks_mut::<4>().0 {
                *p = [p[2], p[1], p[0], 255];
            }
            RgbaImage::from_raw(w as u32, ht as u32, px)
        }
    }

    fn all_black(px: &[u8]) -> bool {
        px.as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0)
    }

    /// Ein `PrintWindow`-Aufruf in ein 32-Bit-Bild (BGRX, oben zuerst).
    unsafe fn print(h: HWND, w: i32, ht: i32, flags: u32) -> Option<Vec<u8>> {
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, ht);
            let old = SelectObject(mem, bmp.into());
            let ok = PrintWindow(h, mem, PRINT_WINDOW_FLAGS(flags)).as_bool();
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -ht,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * ht * 4) as usize];
            let lines = if ok {
                GetDIBits(
                    mem,
                    bmp,
                    0,
                    ht as u32,
                    Some(px.as_mut_ptr() as *mut _),
                    &mut info,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            (lines != 0).then_some(px)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WindowInfo;
    use image::RgbaImage;
    pub fn is_window(_: isize) -> bool {
        false
    }
    pub fn list() -> Vec<WindowInfo> {
        Vec::new()
    }
    pub fn capture(_: isize) -> Option<RgbaImage> {
        None
    }
}
