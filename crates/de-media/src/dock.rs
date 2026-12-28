// SPDX-License-Identifier: GPL-3.0-or-later
//! Dock a program window firmly onto a display (see docs/design/2026-12-23-feste-apps.md).
//!
//! The window sits in the bottom-right corner of the screen, only one pixel protruding into it,
//! almost ctransparent and transparent to the mouse. Fully outside, Chromium programs would stop
//! rendering. The old position and style are stored as properties on the window itself, so it can
//! also be put back after a crash.

use crate::cursor::{self, Edge};
use crate::window::{WindowMatch, capture_handle, list_windows};
use crate::{Frame, FrameSource, MediaError};
use image::RgbaImage;
use std::time::{Duration, Instant};

/// Image refresh interval, as long as the mouse pointer is on the display.
const POINTER_INTERVAL: Duration = Duration::from_millis(33);
/// How often the program is started at most when its window is missing.
const LAUNCH_TRIES: u32 = 2;
const LAUNCH_WAIT: Duration = Duration::from_secs(25);

static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Docks a window firmly onto a display and returns its image together with the mouse pointer.
pub struct DockSource {
    target: WindowMatch,
    size: (u32, u32),
    interval: Duration,
    launch: Option<String>,
    edge: Option<Edge>,
    handle: Option<isize>,
    last: Option<RgbaImage>,
    tries: u32,
    launched: Option<Instant>,
}

impl DockSource {
    pub fn new(
        target: WindowMatch,
        size: (u32, u32),
        interval: Duration,
        launch: Option<String>,
        edge: Option<Edge>,
    ) -> Self {
        Self {
            target,
            size,
            interval: interval.max(crate::MIN_DELAY),
            launch,
            edge,
            handle: None,
            last: None,
            tries: 0,
            launched: None,
        }
    }

    fn release(&mut self) {
        if let Some(h) = self.handle.take() {
            cursor::unregister(h);
            restore(h);
        }
    }

    /// Look for the window; if it is missing, start the program.
    fn search(&mut self) {
        let list = list_windows();
        // Only the same program: a foreign window with the same title must not be made to
        // disappear.
        let found = self
            .target
            .find(&list)
            .filter(|w| w.exe.eq_ignore_ascii_case(&self.target.exe));
        if let Some(w) = found {
            self.handle = Some(w.handle);
            self.tries = LAUNCH_TRIES;
            return;
        }
        let waited = self.launched.is_none_or(|t| t.elapsed() > LAUNCH_WAIT);
        if self.tries < LAUNCH_TRIES
            && waited
            && let Some(cmd) = &self.launch
        {
            self.tries += 1;
            self.launched = Some(Instant::now());
            launch(cmd);
        }
    }
}

impl Drop for DockSource {
    fn drop(&mut self) {
        self.release();
    }
}

impl FrameSource for DockSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        if self.handle.is_some_and(|h| !imp::is_window(h)) {
            if let Some(h) = self.handle.take() {
                cursor::unregister(h);
            }
            self.last = None;
        }
        if self.handle.is_none() {
            self.search();
        }
        let Some(h) = self.handle else {
            // Program not open: dark image, until its window is (again) there.
            return Ok(Frame {
                image: RgbaImage::from_pixel(
                    self.size.0.max(1),
                    self.size.1.max(1),
                    image::Rgba([0, 0, 0, 255]),
                ),
                delay: Duration::from_secs(1),
            });
        };
        if !STOPPED.load(std::sync::atomic::Ordering::SeqCst) {
            imp::place(h, self.size);
        }
        if let Some(img) = capture_handle(h) {
            self.last = Some(img);
        }
        let mut image = self.last.clone().unwrap_or_else(|| {
            RgbaImage::from_pixel(
                self.size.0.max(1),
                self.size.1.max(1),
                image::Rgba([0, 0, 0, 255]),
            )
        });
        let pointer = self
            .edge
            .and_then(|e| cursor::update(h, image.dimensions(), e));
        if let Some((x, y)) = pointer {
            cursor::draw(&mut image, x, y);
        }
        Ok(Frame {
            image,
            delay: if pointer.is_some() {
                POINTER_INTERVAL.min(self.interval)
            } else {
                self.interval
            },
        })
    }
}

/// Move the window back to where it was before docking.
pub fn restore(h: isize) {
    imp::restore(h);
}

/// Move all docked windows back (on exit and after a crash).
pub fn restore_all() {
    imp::restore_all();
}

/// On exit: move everything back and dock nothing more.
pub fn shutdown() {
    STOPPED.store(true, std::sync::atomic::Ordering::SeqCst);
    // Wait for a docking currently in progress.
    std::thread::sleep(Duration::from_millis(60));
    restore_all();
}

/// What the program of a window can be restarted with: identifier of a Store app
/// (`shell:AppsFolder\…`) or the full path of the program file.
pub fn launch_target(h: isize) -> Option<String> {
    imp::launch_target(h)
}

/// Starts a program via Explorer, thus without the admin rights of Display Engine.
pub fn launch(cmd: &str) {
    if cmd.trim().is_empty() || cmd.contains('"') {
        return;
    }
    let _ = std::process::Command::new("explorer.exe").arg(cmd).spawn();
}

/// When dragging over the display and back: mouse hits the window (`true`) or passes through.
pub(crate) fn hit_testable(h: isize, on: bool) {
    imp::hit_testable(h, on);
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{BOOL, PCWSTR, PWSTR, w};

    const MARK: PCWSTR = w!("DisplayEngine.Dock");
    const POS: PCWSTR = w!("DisplayEngine.Dock.Pos");
    const SIZE: PCWSTR = w!("DisplayEngine.Dock.Size");
    const STYLE: PCWSTR = w!("DisplayEngine.Dock.Style");
    /// Bit in `STYLE`: The window was maximized.
    const WAS_MAX: usize = 1 << 40;

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut _)
    }

    pub fn is_window(h: isize) -> bool {
        unsafe { IsWindow(Some(hwnd(h))).as_bool() }
    }

    fn pack(a: i32, b: i32) -> usize {
        ((a as u32 as usize) << 32) | b as u32 as usize
    }
    fn unpack(v: usize) -> (i32, i32) {
        ((v >> 32) as u32 as i32, v as u32 as i32)
    }

    unsafe fn put(h: HWND, k: PCWSTR, v: usize) {
        unsafe {
            let _ = SetPropW(h, k, Some(HANDLE(v as *mut _)));
        }
    }
    unsafe fn take(h: HWND, k: PCWSTR) -> usize {
        unsafe { RemovePropW(h, k).map(|v| v.0 as usize).unwrap_or(0) }
    }

    unsafe extern "system" fn rightmost(_: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> BOOL {
        unsafe {
            let best = &mut *(l.0 as *mut Option<RECT>);
            if best.is_none_or(|b| (*r).right > b.right) {
                *best = Some(*r);
            }
        }
        true.into()
    }

    /// Last image point at the bottom right of the right screen. From there the window only
    /// protrudes into empty space.
    fn corner() -> (i32, i32) {
        let mut best: Option<RECT> = None;
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(rightmost),
                LPARAM(&mut best as *mut _ as isize),
            );
        }
        best.map_or((0, 0), |r| (r.right - 1, r.bottom - 1))
    }

    /// Dock (the first time) and keep position and size.
    pub fn place(h: isize, size: (u32, u32)) {
        let h = hwnd(h);
        unsafe {
            if GetPropW(h, MARK).is_invalid() {
                let max = IsZoomed(h).as_bool();
                if max || IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                }
                let mut r = RECT::default();
                if GetWindowRect(h, &mut r).is_err() {
                    return;
                }
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                put(h, POS, pack(r.left, r.top));
                put(h, SIZE, pack(r.right - r.left, r.bottom - r.top));
                put(h, STYLE, ex as usize | if max { WAS_MAX } else { 0 });
                put(h, MARK, 1);
                SetWindowLongW(
                    h,
                    GWL_EXSTYLE,
                    (ex | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as i32,
                );
                let _ = SetLayeredWindowAttributes(h, Default::default(), 1, LWA_ALPHA);
            }
            if IsIconic(h).as_bool() || IsZoomed(h).as_bool() {
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            let (mut o, mut c) = (RECT::default(), RECT::default());
            if GetWindowRect(h, &mut o).is_err() || GetClientRect(h, &mut c).is_err() {
                return;
            }
            let (x, y) = corner();
            let want = (
                size.0 as i32 + (o.right - o.left) - c.right,
                size.1 as i32 + (o.bottom - o.top) - c.bottom,
            );
            let moved = (o.left, o.top) != (x, y);
            let sized = (c.right, c.bottom) != (size.0 as i32, size.1 as i32);
            // Programs with a minimum size do not accept the size: not on every image anew.
            let asked = GetPropW(h, w!("DisplayEngine.Dock.Asked")).0 as usize;
            let ask = pack(want.0, want.1);
            if moved || (sized && asked != ask) {
                put(h, w!("DisplayEngine.Dock.Asked"), ask);
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    want.0,
                    want.1,
                    SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }

    pub fn hit_testable(h: isize, on: bool) {
        let h = hwnd(h);
        unsafe {
            if GetPropW(h, MARK).is_invalid() {
                return;
            }
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let new = if on {
                ex & !WS_EX_TRANSPARENT.0
            } else {
                ex | WS_EX_TRANSPARENT.0
            };
            if new != ex {
                SetWindowLongW(h, GWL_EXSTYLE, new as i32);
            }
        }
    }

    pub fn restore(h: isize) {
        let h = hwnd(h);
        unsafe {
            if GetPropW(h, MARK).is_invalid() {
                return;
            }
            take(h, MARK);
            take(h, w!("DisplayEngine.Dock.Asked"));
            let (x, y) = unpack(take(h, POS));
            let (w, ht) = unpack(take(h, SIZE));
            let style = take(h, STYLE);
            let _ = SetLayeredWindowAttributes(h, Default::default(), 255, LWA_ALPHA);
            SetWindowLongW(h, GWL_EXSTYLE, style as u32 as i32);
            let after = if style as u32 & WS_EX_TOPMOST.0 != 0 {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                h,
                Some(after),
                x,
                y,
                w,
                ht,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS,
            );
            if style & WAS_MAX != 0 {
                let _ = ShowWindowAsync(h, SW_MAXIMIZE);
            }
        }
    }

    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if !GetPropW(h, MARK).is_invalid() {
                (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
            }
        }
        true.into()
    }

    pub fn restore_all() {
        let mut v: Vec<isize> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
        }
        for h in v {
            restore(h);
        }
    }

    pub fn launch_target(h: isize) -> Option<String> {
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd(h), Some(&mut pid));
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let app = GetApplicationUserModelId(p, &mut len, Some(PWSTR(buf.as_mut_ptr())));
            let out = if app.is_ok() && len > 1 {
                let id = String::from_utf16_lossy(&buf[..len as usize - 1]);
                Some(format!("shell:AppsFolder\\{id}"))
            } else {
                len = buf.len() as u32;
                QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                    .ok()
                    .map(|_| String::from_utf16_lossy(&buf[..len as usize]))
            };
            let _ = CloseHandle(p);
            out
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn positions_survive_packing() {
            for p in [(0, 0), (-1920, 40), (1919, -1), (i32::MIN, i32::MAX)] {
                assert_eq!(super::unpack(super::pack(p.0, p.1)), p);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_window(_: isize) -> bool {
        false
    }
    pub fn place(_: isize, _: (u32, u32)) {}
    pub fn hit_testable(_: isize, _: bool) {}
    pub fn restore(_: isize) {}
    pub fn restore_all() {}
    pub fn launch_target(_: isize) -> Option<String> {
        None
    }
}
