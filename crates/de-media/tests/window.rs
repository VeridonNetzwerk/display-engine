// SPDX-License-Identifier: GPL-3.0-or-later
use de_media::window::{WindowInfo, WindowMatch};

fn w(h: isize, exe: &str, title: &str) -> WindowInfo {
    WindowInfo {
        handle: h,
        title: title.into(),
        exe: exe.into(),
    }
}

#[test]
fn window_is_found_by_exe_and_title_then_exe_then_title() {
    let list = vec![
        w(1, "obs64.exe", "OBS 30 - Szene"),
        w(2, "notepad.exe", "Notizen.txt - Editor"),
        w(3, "notepad.exe", "Ohne Titel - Editor"),
        w(4, "other.exe", "Ohne Titel - Editor"),
    ];
    let m = WindowMatch::parse("notepad.exe|Ohne Titel - Editor");
    assert_eq!(m.find(&list).unwrap().handle, 3);
    // Titel geändert (andere Datei offen): gleiches Programm reicht.
    let m = WindowMatch::parse("notepad.exe|Weg.txt - Editor");
    assert_eq!(m.find(&list).unwrap().handle, 2);
    // Programm unbekannt: über den Titel.
    let m = WindowMatch::parse("OBS 30 - Szene");
    assert_eq!(m.find(&list).unwrap().handle, 1);
    assert!(WindowMatch::parse("x.exe|nichts").find(&list).is_none());
    assert_eq!(
        WindowMatch::parse("a.exe|b|c").to_spec(),
        "a.exe|b|c",
        "Titel darf | enthalten"
    );
}

#[cfg(windows)]
#[test]
fn own_window_content_is_captured() {
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, wp, lp) }
    }
    unsafe {
        let inst = GetModuleHandleW(None).unwrap();
        let brush = CreateSolidBrush(COLORREF(0x0030_20E0)); // BGR: rot E0, grün 20, blau 30
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc_),
            hInstance: inst.into(),
            lpszClassName: w!("DeMediaTestFenster"),
            hbrBackground: brush,
            ..Default::default()
        };
        RegisterClassW(&class);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("DeMediaTestFenster"),
            w!("Testfenster"),
            WS_POPUP,
            -2000,
            -2000,
            200,
            100,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .unwrap();
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
        let img = de_media::window::capture_handle(h.0 as isize).expect("Bild");
        assert_eq!(img.dimensions(), (200, 100));
        let p = img.get_pixel(100, 50).0;
        assert_eq!(p, [0xE0, 0x20, 0x30, 255], "Fensterfarbe");
        let _ = DestroyWindow(h);
    }
}

#[test]
fn web_addresses_are_normalized() {
    use de_media::web::normalize_url;
    assert_eq!(normalize_url("example.org"), "https://example.org");
    assert_eq!(normalize_url(" http://x.de/a "), "http://x.de/a");
    assert_eq!(
        normalize_url(r"C:\Meine Seiten\uhr.html"),
        "file:///C:/Meine%20Seiten/uhr.html"
    );
}

#[cfg(windows)]
#[test]
fn local_html_page_is_rendered() {
    use de_media::FrameSource;
    let d = std::env::temp_dir().join(format!("de-media-web-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let page = d.join("seite.html");
    std::fs::write(
        &page,
        "<html><body style='margin:0;background:rgb(30,200,90)'></body></html>",
    )
    .unwrap();
    let mut src = de_media::web::WebSource::open(
        page.to_str().unwrap(),
        (320, 120),
        std::time::Duration::from_millis(200),
    )
    .unwrap();
    // Die ersten Bilder können noch weiß sein, bis die Seite geladen ist.
    let mut last = None;
    for _ in 0..40 {
        let f = src.next_frame().expect("Bild vom Browser");
        let p = f
            .image
            .get_pixel(f.image.width() / 2, f.image.height() / 2)
            .0;
        last = Some((f.image.dimensions(), p));
        if p[1] > 180 && p[0] < 60 {
            break;
        }
    }
    let (dims, p) = last.unwrap();
    assert!(dims.0 >= 320 && dims.1 >= 120, "Größe {dims:?}");
    assert!(p[1] > 180 && p[0] < 60 && p[2] < 120, "Seitenfarbe {p:?}");
}
