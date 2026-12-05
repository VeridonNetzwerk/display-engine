// SPDX-License-Identifier: GPL-3.0-or-later
//! Webseiten und lokale HTML-Dateien über WebView2 (in Windows 11 eingebaut).
//!
//! Ein eigener Thread hält ein unsichtbares WebView2 in Displaygröße und fotografiert es im
//! eingestellten Takt ab (`CapturePreview`). Der Browser selbst läuft in eigenen
//! `msedgewebview2.exe`-Prozessen. Seine Daten liegen in
//! `%LOCALAPPDATA%\Display Engine\WebView2`.
//!
//! Läuft Display Engine mit Adminrechten, liegt das alles in einem Hilfsprozess ohne
//! Adminrechte (siehe [`crate::web_helper`]).

use crate::{Frame, FrameSource, MediaError};
use image::RgbaImage;
use std::path::Path;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

/// Macht aus einer Eingabe eine Adresse: `https://…`, `file:///…` oder ein Dateipfad.
pub fn normalize_url(input: &str) -> String {
    let s = input.trim();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file:") {
        return s.to_string();
    }
    let p = Path::new(s);
    if p.is_absolute() {
        let mut out = String::from("file:///");
        out.push_str(&s.replace('\\', "/").replace(' ', "%20"));
        return out;
    }
    format!("https://{s}")
}

pub struct WebSource {
    rx: Receiver<Result<RgbaImage, String>>,
}

impl WebSource {
    /// Startet den Browser-Thread. `size` ist die Seitengröße in Pixeln.
    pub fn open(url: &str, size: (u32, u32), interval: Duration) -> Result<Self, MediaError> {
        let (tx, rx) = sync_channel(1);
        let url = normalize_url(url);
        let interval = interval.max(Duration::from_millis(100));
        #[cfg(windows)]
        if crate::web_helper::wanted() {
            crate::web_helper::spawn(url, size, interval, tx).map_err(MediaError::Unreadable)?;
            return Ok(Self { rx });
        }
        std::thread::Builder::new()
            .name("web".into())
            .spawn(move || run_browser(&url, size, interval, &mut |m| tx.send(m).is_ok()))
            .map_err(|e| MediaError::Unreadable(e.to_string()))?;
        Ok(Self { rx })
    }
}

impl FrameSource for WebSource {
    fn next_frame(&mut self) -> Result<Frame, MediaError> {
        match self.rx.recv() {
            Ok(Ok(image)) => Ok(Frame {
                image,
                // Der Browser-Thread hält den Takt; hier nur sofort weiter.
                delay: crate::MIN_DELAY,
            }),
            Ok(Err(e)) => Err(MediaError::Unreadable(e)),
            Err(_) => Err(MediaError::Unreadable("Browser beendet".into())),
        }
    }
}

/// Ziel für Bilder und Fehler des Browsers. Gibt `false` zurück, wenn niemand mehr zuhört.
pub type Sink<'a> = &'a mut dyn FnMut(Result<RgbaImage, String>) -> bool;

/// Lässt den Browser in diesem Thread laufen, bis `sink` `false` meldet.
pub fn run_browser(url: &str, size: (u32, u32), interval: Duration, sink: Sink) {
    imp::run(url, size, interval, sink)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::time::Instant;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Com::StructuredStorage::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{HRESULT, HSTRING, PCWSTR, w};

    unsafe extern "system" fn wnd_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, wp, lp) }
    }

    fn data_dir() -> std::path::PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("Display Engine").join("WebView2")
    }

    fn describe(e: &webview2_com::Error) -> String {
        match e {
            webview2_com::Error::WindowsError(w) if w.code() == HRESULT::from_win32(2) => {
                "Die WebView2-Laufzeit von Microsoft fehlt. In Windows 11 ist sie normalerweise \
                 dabei; sonst gibt es sie kostenlos bei Microsoft."
                    .into()
            }
            webview2_com::Error::WindowsError(w) => {
                format!("WebView2: {} ({:#010x})", w.message(), w.code().0)
            }
            other => format!("WebView2: {other:?}"),
        }
    }

    pub fn run(url: &str, size: (u32, u32), interval: Duration, sink: Sink) {
        if let Err(e) = unsafe { run_inner(url, size, interval, sink) } {
            sink(Err(describe(&e)));
        }
    }

    unsafe fn run_inner(url: &str, size: (u32, u32), interval: Duration, sink: Sink) -> Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let inst = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: inst.into(),
                lpszClassName: w!("DisplayEngineWeb"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let (w, h) = (size.0.max(16) as i32, size.1.max(16) as i32);
            // Sichtbar, aber weit außerhalb des Bildschirms: Ein verstecktes WebView zeichnet nicht.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("DisplayEngineWeb"),
                w!("Display Engine Web"),
                WS_POPUP,
                -32000,
                -32000,
                w,
                h,
                None,
                None,
                Some(inst.into()),
                None,
            )?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

            let options = CoreWebView2EnvironmentOptions::default();
            options.set_additional_browser_arguments(
                "--disable-backgrounding-occluded-windows --disable-renderer-backgrounding \
                 --disable-background-timer-throttling --autoplay-policy=no-user-gesture-required"
                    .into(),
            );
            let options: ICoreWebView2EnvironmentOptions = options.into();
            let dir = HSTRING::from(data_dir().as_os_str());
            let (etx, erx) = std::sync::mpsc::channel();
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    CreateCoreWebView2EnvironmentWithOptions(
                        PCWSTR::null(),
                        &dir,
                        &options,
                        &handler,
                    )
                    .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |hr, env| {
                    hr?;
                    etx.send(env)
                        .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
                    Ok(())
                }),
            )?;
            let env = erx
                .recv()
                .map_err(|_| webview2_com::Error::SendError)?
                .ok_or(webview2_com::Error::WindowsError(E_POINTER.into()))?;

            let (ctx, crx) = std::sync::mpsc::channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    env.CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(move |hr, c| {
                    hr?;
                    ctx.send(c)
                        .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
                    Ok(())
                }),
            )?;
            let controller = crx
                .recv()
                .map_err(|_| webview2_com::Error::SendError)?
                .ok_or(webview2_com::Error::WindowsError(E_POINTER.into()))?;
            controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            })?;
            controller.SetIsVisible(true)?;
            let webview = controller.CoreWebView2()?;
            if let Ok(settings) = webview.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetAreDevToolsEnabled(false);
            }
            // Erstes Bild erst nach dem Laden (höchstens 10 s warten).
            let loaded = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = loaded.clone();
            let handler = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(())
            }));
            let mut token = 0i64;
            webview.add_NavigationCompleted(&handler, &mut token)?;
            webview.Navigate(&HSTRING::from(url))?;
            let started = Instant::now();
            while !loaded.load(std::sync::atomic::Ordering::Relaxed)
                && started.elapsed() < Duration::from_secs(10)
            {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            }
            let _ = webview.remove_NavigationCompleted(token);

            // Kurz Zeit zum Zeichnen lassen.
            let mut next = Instant::now() + Duration::from_millis(150);
            loop {
                // Nachrichten abarbeiten, bis das nächste Bild fällig ist.
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let now = Instant::now();
                if now < next {
                    let ms = (next - now).as_millis().min(100) as u32;
                    MsgWaitForMultipleObjects(None, false, ms, QS_ALLINPUT);
                    continue;
                }
                next += interval;
                if next < Instant::now() {
                    next = Instant::now() + interval;
                }
                let shot = capture(&webview);
                let stop = match shot {
                    Ok(img) => !sink(Ok(img)),
                    Err(e) => !sink(Err(describe(&e))),
                };
                if stop {
                    break;
                }
            }
            let _ = controller.Close();
            let _ = DestroyWindow(hwnd);
            Ok(())
        }
    }

    unsafe fn capture(webview: &ICoreWebView2) -> Result<RgbaImage> {
        unsafe {
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let wv = webview.clone();
            let s2 = stream.clone();
            CapturePreviewCompletedHandler::wait_for_async_operation(
                Box::new(move |handler| {
                    wv.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &s2, &handler)
                        .map_err(webview2_com::Error::WindowsError)
                }),
                Box::new(|hr| {
                    hr?;
                    Ok(())
                }),
            )?;
            let hg = GetHGlobalFromStream(&stream)?;
            let len = GlobalSize(hg);
            let ptr = GlobalLock(hg) as *const u8;
            if ptr.is_null() || len == 0 {
                return Err(webview2_com::Error::CallbackError("leeres Bild".into()));
            }
            let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
            let _ = GlobalUnlock(hg);
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .map(|i| i.to_rgba8())
                .map_err(|e| webview2_com::Error::CallbackError(e.to_string()))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn run(_: &str, _: (u32, u32), _: Duration, sink: Sink) {
        sink(Err("Webseiten gehen bisher nur unter Windows".into()));
    }
}
