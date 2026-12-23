// SPDX-License-Identifier: GPL-3.0-or-later
//! Mauszeiger auf dem Display: Über eine gewählte Bildschirmkante geht die Maus auf ein
//! angedocktes Fenster (siehe `dock`) und über dieselbe Kante zurück.
//!
//! Ein Maus-Hook läuft nur, solange ein solches Fenster gezeigt wird. Ist die Maus auf dem Display,
//! gehen Bewegung, Tasten und Rad als Nachrichten an das Fenster.

use image::{Rgba, RgbaImage};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Bildschirmkante, über die es aufs Display geht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

/// So weit (in Pixeln) muss die Maus gegen die Kante gedrückt werden.
const PUSH: i32 = 160;
/// Pause, nach der das Drücken neu beginnt.
const PUSH_PAUSE: Duration = Duration::from_millis(400);
/// Ohne neues Bild so lange gilt ein Fenster als tot, die Maus wird frei.
const DEAD_AFTER: Duration = Duration::from_secs(3);

struct Target {
    h: isize,
    size: (u32, u32),
    edge: Edge,
    beat: Instant,
}

struct Pointer {
    targets: Vec<Target>,
    /// Fenster und Lage darin, solange die Maus auf dem Display ist.
    inside: Option<(isize, i32, i32)>,
    push: (i32, Option<Instant>),
}

static POINTER: Mutex<Pointer> = Mutex::new(Pointer {
    targets: Vec::new(),
    inside: None,
    push: (0, None),
});

fn state() -> std::sync::MutexGuard<'static, Pointer> {
    POINTER.lock().unwrap_or_else(|e| e.into_inner())
}

impl Pointer {
    fn alive(&self, h: isize, now: Instant) -> Option<&Target> {
        self.targets
            .iter()
            .find(|t| t.h == h && now.duration_since(t.beat) < DEAD_AFTER)
    }

    /// Bewegung auf dem Display. `false`: über die Kante zurück auf den Bildschirm.
    fn step(&mut self, dx: i32, dy: i32, now: Instant) -> bool {
        let Some((h, x, y)) = self.inside else {
            return false;
        };
        let Some(t) = self.alive(h, now) else {
            self.inside = None;
            return false;
        };
        let (w, ht) = (t.size.0.max(1) as i32, t.size.1.max(1) as i32);
        let (nx, ny) = (x + dx, y + dy);
        let left = match t.edge {
            Edge::Bottom => ny < 0,
            Edge::Top => ny >= ht,
            Edge::Left => nx >= w,
            Edge::Right => nx < 0,
        };
        if left {
            self.inside = None;
            return false;
        }
        self.inside = Some((h, nx.clamp(0, w - 1), ny.clamp(0, ht - 1)));
        true
    }

    /// Bewegung auf dem Bildschirm: `over` ist, wie weit die Maus über jede Kante hinaus will,
    /// `along` ihre Lage (0–1) waagerecht und senkrecht. `true`: jetzt aufs Display.
    fn push(&mut self, over: impl Fn(Edge) -> i32, along: (f32, f32), now: Instant) -> bool {
        let hit = self
            .targets
            .iter()
            .filter(|t| now.duration_since(t.beat) < DEAD_AFTER)
            .find_map(|t| Some((over(t.edge), t)).filter(|(o, _)| *o > 0));
        let Some((o, t)) = hit else {
            self.push = (0, None);
            return false;
        };
        let fresh = self
            .push
            .1
            .is_some_and(|l| now.duration_since(l) < PUSH_PAUSE);
        let sum = o.min(PUSH / 2) + if fresh { self.push.0 } else { 0 };
        if sum < PUSH {
            self.push = (sum, Some(now));
            return false;
        }
        let (w, h) = (t.size.0.max(1) as i32, t.size.1.max(1) as i32);
        let x = ((along.0 * w as f32) as i32).clamp(0, w - 1);
        let y = ((along.1 * h as f32) as i32).clamp(0, h - 1);
        self.inside = Some(match t.edge {
            Edge::Bottom => (t.h, x, 0),
            Edge::Top => (t.h, x, h - 1),
            Edge::Left => (t.h, w - 1, y),
            Edge::Right => (t.h, 0, y),
        });
        self.push = (0, None);
        true
    }
}

/// Meldet ein neues Bild eines angedockten Fensters. Liefert die Lage des Mauszeigers darin,
/// wenn er gerade auf diesem Display ist.
pub(crate) fn update(h: isize, size: (u32, u32), edge: Edge) -> Option<(i32, i32)> {
    let now = Instant::now();
    let mut s = state();
    match s.targets.iter_mut().find(|t| t.h == h) {
        Some(t) => {
            t.size = size;
            t.edge = edge;
            t.beat = now;
        }
        None => {
            s.targets.push(Target {
                h,
                size,
                edge,
                beat: now,
            });
            drop(s);
            imp::start();
            s = state();
        }
    }
    s.inside.filter(|i| i.0 == h).map(|(_, x, y)| (x, y))
}

pub(crate) fn unregister(h: isize) {
    let empty = {
        let mut s = state();
        s.targets.retain(|t| t.h != h);
        if s.inside.is_some_and(|i| i.0 == h) {
            s.inside = None;
        }
        s.targets.is_empty()
    };
    if empty {
        imp::stop();
    }
}

/// Eigener Pfeil: weiß mit dunklem Rand.
pub(crate) fn draw(img: &mut RgbaImage, x: i32, y: i32) {
    const SHAPE: [&str; 17] = [
        "#",
        "##",
        "#.#",
        "#..#",
        "#...#",
        "#....#",
        "#.....#",
        "#......#",
        "#.......#",
        "#........#",
        "#.....#####",
        "#..#..#",
        "#.# #..#",
        "##  #..#",
        "#    #..#",
        "     #..#",
        "      ##",
    ];
    let (w, h) = (img.width() as i32, img.height() as i32);
    for (r, line) in SHAPE.iter().enumerate() {
        for (c, ch) in line.bytes().enumerate() {
            let (px, py) = (x + c as i32, y + r as i32);
            let color = match ch {
                b'#' => Rgba([20, 20, 20, 255]),
                b'.' => Rgba([255, 255, 255, 255]),
                _ => continue,
            };
            if px >= 0 && py >= 0 && px < w && py < h {
                img.put_pixel(px as u32, py as u32, color);
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{Edge, state};
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL,
        MONITORINFO, MonitorFromPoint, ScreenToClient,
    };
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetDoubleClickTime, VK_CONTROL, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
        VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Was der Hook an den Nachrichten-Thread weitergibt (der Hook selbst muss sofort fertig sein).
    enum Do {
        Enter(isize),
        Leave(isize),
        Mouse {
            h: isize,
            x: i32,
            y: i32,
            msg: u32,
            data: u16,
        },
    }

    struct Running {
        thread: u32,
        tx: Sender<Do>,
    }
    static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

    fn running() -> std::sync::MutexGuard<'static, Option<Running>> {
        RUNNING.lock().unwrap_or_else(|e| e.into_inner())
    }

    thread_local! {
        static TX: std::cell::RefCell<Option<Sender<Do>>> = const { std::cell::RefCell::new(None) };
    }

    pub fn start() {
        let mut r = running();
        if r.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (id_tx, id_rx) = channel();
        let hook_tx = tx.clone();
        let hook = std::thread::Builder::new()
            .name("cursor-hook".into())
            .spawn(move || hook_loop(hook_tx, id_tx));
        let post = std::thread::Builder::new()
            .name("cursor-post".into())
            .spawn(move || post_loop(rx));
        if hook.is_err() || post.is_err() {
            return;
        }
        if let Ok(thread) = id_rx.recv_timeout(Duration::from_secs(2)) {
            *r = Some(Running { thread, tx });
        }
    }

    pub fn stop() {
        if let Some(r) = running().take() {
            unsafe {
                let _ = PostThreadMessageW(r.thread, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            drop(r.tx);
        }
    }

    fn hook_loop(tx: Sender<Do>, ready: Sender<u32>) {
        TX.with(|t| *t.borrow_mut() = Some(tx));
        unsafe {
            let mut msg = MSG::default();
            // Nachrichtenschlange anlegen, bevor `stop` hineinschreiben kann.
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0) else {
                return;
            };
            let _ = ready.send(GetCurrentThreadId());
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(hook);
        }
        TX.with(|t| *t.borrow_mut() = None);
    }

    fn send(d: Do) {
        TX.with(|t| {
            if let Some(tx) = &*t.borrow() {
                let _ = tx.send(d);
            }
        });
    }

    /// Spiele sperren die Maus ein oder verstecken sie: dann nicht wechseln.
    fn mouse_is_free() -> bool {
        unsafe {
            let mut clip = RECT::default();
            let _ = GetClipCursor(&mut clip);
            let full = clip.right - clip.left >= GetSystemMetrics(SM_CXVIRTUALSCREEN)
                && clip.bottom - clip.top >= GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let mut ci = CURSORINFO {
                cbSize: size_of::<CURSORINFO>() as u32,
                ..Default::default()
            };
            let shown = GetCursorInfo(&mut ci).is_err() || ci.flags.0 != 0;
            let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
                .iter()
                .any(|k| GetAsyncKeyState(k.0 as i32) < 0);
            full && shown && !pressed
        }
    }

    unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: Bei WH_MOUSE_LL zeigt lParam auf ein MSLLHOOKSTRUCT.
        if code >= 0 && handle(w.0 as u32, unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) }) {
            return LRESULT(1);
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }

    /// `true`: Ereignis gehört dem Display und wird nicht weitergereicht.
    fn handle(msg: u32, m: &MSLLHOOKSTRUCT) -> bool {
        let mut cur = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut cur);
        }
        let now = Instant::now();
        let mut s = state();
        if let Some((h, _, _)) = s.inside {
            let (dx, dy) = if msg == WM_MOUSEMOVE {
                (m.pt.x - cur.x, m.pt.y - cur.y)
            } else {
                (0, 0)
            };
            let stays = s.step(dx, dy, now);
            let at = s.inside;
            drop(s);
            match at {
                Some((h, x, y)) if stays => send(Do::Mouse {
                    h,
                    x,
                    y,
                    msg,
                    data: (m.mouseData >> 16) as u16,
                }),
                _ => send(Do::Leave(h)),
            }
            return stays;
        }
        if msg != WM_MOUSEMOVE || s.targets.is_empty() {
            return false;
        }
        unsafe {
            // Hinter der Kante liegt ein weiterer Bildschirm: ganz normal weiter.
            if !MonitorFromPoint(m.pt, MONITOR_DEFAULTTONULL).is_invalid() {
                s.push = (0, None);
                return false;
            }
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(MonitorFromPoint(cur, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool()
            {
                return false;
            }
            let r = mi.rcMonitor;
            let over = |e: Edge| match e {
                Edge::Bottom => m.pt.y - (r.bottom - 1),
                Edge::Top => r.top - m.pt.y,
                Edge::Left => r.left - m.pt.x,
                Edge::Right => m.pt.x - (r.right - 1),
            };
            let along = (
                (cur.x - r.left) as f32 / (r.right - r.left).max(1) as f32,
                (cur.y - r.top) as f32 / (r.bottom - r.top).max(1) as f32,
            );
            if !mouse_is_free() || !s.push(over, along, now) {
                return false;
            }
        }
        if let Some((h, _, _)) = s.inside {
            drop(s);
            send(Do::Enter(h));
        }
        true
    }

    /// Zuletzt gedrückte Taste (für Doppelklicks) und das Fenster, das gedrückt gehalten wird.
    #[derive(Default)]
    struct Press {
        last: Option<(u32, i32, i32, Instant)>,
        held: Option<HWND>,
    }

    fn post_loop(rx: Receiver<Do>) {
        let mut p = Press::default();
        while let Ok(d) = rx.recv() {
            match d {
                Do::Enter(h) => crate::dock::hit_testable(h, true),
                Do::Leave(h) => {
                    p = Press::default();
                    crate::dock::hit_testable(h, false);
                }
                Do::Mouse { h, x, y, msg, data } => post(&mut p, h, (x, y), msg, data),
            }
        }
    }

    /// Tiefstes Kindfenster an einer Stelle (Client-Koordinaten des Hauptfensters).
    unsafe fn child_at(top: HWND, screen: POINT) -> HWND {
        let mut h = top;
        for _ in 0..16 {
            let mut c = screen;
            unsafe {
                let _ = ScreenToClient(h, &mut c);
                let n = ChildWindowFromPointEx(
                    h,
                    c,
                    CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
                );
                if n.is_invalid() || n == h {
                    break;
                }
                h = n;
            }
        }
        h
    }

    fn lparam(p: POINT) -> LPARAM {
        LPARAM(((p.y as u16 as u32) << 16 | p.x as u16 as u32) as i32 as isize)
    }

    fn post(p: &mut Press, top: isize, at: (i32, i32), msg: u32, data: u16) {
        let top = HWND(top as *mut _);
        unsafe {
            let mut screen = POINT { x: at.0, y: at.1 };
            if !ClientToScreen(top, &mut screen).as_bool() {
                return;
            }
            let down = matches!(
                msg,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
            );
            let up = matches!(
                msg,
                WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP
            );
            let target = p.held.unwrap_or_else(|| child_at(top, screen));
            let mut msg = msg;
            if down {
                focus(top);
                let now = Instant::now();
                let double = p.last.is_some_and(|(m, x, y, t)| {
                    m == msg
                        && (x - at.0).abs() <= 4
                        && (y - at.1).abs() <= 4
                        && now.duration_since(t).as_millis() < GetDoubleClickTime() as u128
                });
                p.last = (!double).then_some((msg, at.0, at.1, now));
                p.held = Some(target);
                // WM_xBUTTONDBLCLK liegt immer zwei über WM_xBUTTONDOWN.
                if double && GetClassLongW(target, GCL_STYLE) & CS_DBLCLKS.0 != 0 {
                    msg += 2;
                }
            }
            let mut keys = 0usize;
            for (vk, bit) in [(VK_SHIFT, 4), (VK_CONTROL, 8)] {
                if GetAsyncKeyState(vk.0 as i32) < 0 {
                    keys |= bit;
                }
            }
            if p.held.is_some() && !up {
                keys |= match p.last.map(|l| l.0) {
                    Some(WM_RBUTTONDOWN) => 2,
                    Some(WM_MBUTTONDOWN) => 0x10,
                    _ => 1,
                };
            }
            // Rad: Bildschirmkoordinaten; alles andere: Koordinaten im Zielfenster.
            let mut c = screen;
            if !matches!(msg, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
                let _ = ScreenToClient(target, &mut c);
            }
            let w = WPARAM((data as usize) << 16 | keys);
            let _ = PostMessageW(Some(target), msg, w, lparam(c));
            if up {
                p.held = None;
            }
        }
    }

    #[cfg(test)]
    pub fn post_for_test(h: isize, events: &[(i32, i32, u32, u16)]) {
        let mut p = Press::default();
        for (x, y, msg, data) in events {
            post(&mut p, h, (*x, *y), *msg, *data);
            std::thread::sleep(Duration::from_millis(60));
        }
    }

    /// Tastaturfokus: danach tippt man ganz normal in das Fenster.
    unsafe fn focus(h: HWND) {
        unsafe {
            let fg = GetForegroundWindow();
            if fg == h {
                return;
            }
            let me = GetCurrentThreadId();
            let other = GetWindowThreadProcessId(fg, None);
            let joined = other != 0 && AttachThreadInput(me, other, true).as_bool();
            let _ = SetForegroundWindow(h);
            if joined {
                let _ = AttachThreadInput(me, other, false);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn start() {}
    pub fn stop() {}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::dock::DockSource as DockSourceForTest;

    fn pointer(edge: Edge) -> (Pointer, Instant) {
        let now = Instant::now();
        let p = Pointer {
            targets: vec![Target {
                h: 7,
                size: (1920, 480),
                edge,
                beat: now,
            }],
            inside: None,
            push: (0, None),
        };
        (p, now)
    }

    fn cross(p: &mut Pointer, now: Instant) -> bool {
        (0..4).any(|_| p.push(|_| 60, (0.5, 0.25), now))
    }

    #[test]
    fn crosses_only_after_pushing_and_returns_over_the_same_edge() {
        for (edge, at, back) in [
            (Edge::Bottom, (960, 0), (0, -1)),
            (Edge::Top, (960, 479), (0, 1)),
            (Edge::Left, (1919, 120), (1, 0)),
            (Edge::Right, (0, 120), (-1, 0)),
        ] {
            let (mut p, now) = pointer(edge);
            assert!(!p.push(|_| 500, (0.5, 0.25), now), "ein Ruck reicht nicht");
            let (mut p, now) = pointer(edge);
            assert!(cross(&mut p, now));
            assert_eq!(p.inside, Some((7, at.0, at.1)));
            assert!(!p.step(back.0, back.1, now), "{edge:?} zurück");
            assert_eq!(p.inside, None);
        }
    }

    #[test]
    fn other_edges_and_pauses_do_not_count() {
        let (mut p, now) = pointer(Edge::Bottom);
        for _ in 0..9 {
            assert!(!p.push(|e| if e == Edge::Top { 80 } else { 0 }, (0.5, 0.5), now));
        }
        assert!(!p.push(|_| 80, (0.5, 0.5), now));
        assert!(!p.push(|_| 80, (0.5, 0.5), now + Duration::from_millis(900)));
    }

    #[test]
    fn stays_inside_and_frees_the_mouse_when_the_window_dies() {
        let (mut p, now) = pointer(Edge::Bottom);
        assert!(cross(&mut p, now));
        assert!(p.step(9999, 9999, now));
        assert_eq!(p.inside, Some((7, 1919, 479)));
        assert!(!p.step(0, 0, now + Duration::from_secs(4)));
        assert_eq!(p.inside, None);
    }

    #[test]
    fn pointer_is_clipped_at_the_border() {
        let mut img = RgbaImage::new(20, 20);
        draw(&mut img, 18, 18);
        draw(&mut img, -5, -5);
        assert_eq!(img.get_pixel(18, 18).0, [20, 20, 20, 255]);
    }

    /// Echter Durchlauf an einem Browserfenster (öffnet kurz Edge): `cargo test -- --ignored dock`.
    #[cfg(windows)]
    #[test]
    #[ignore = "öffnet ein Fenster"]
    fn docked_browser_takes_clicks_and_goes_back() {
        use crate::FrameSource;
        use crate::window::{WindowMatch, list_windows};
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::*;
        let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/dock.html");
        let dir = std::env::temp_dir()
            .join("display-engine-dock-test")
            .join(std::process::id().to_string());
        struct Kill(std::process::Child);
        impl Drop for Kill {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let browser = std::process::Command::new(edge)
            .arg(format!("--user-data-dir={}", dir.display()))
            .args([
                "--no-first-run",
                "--window-size=900,600",
                "--window-position=200,150",
            ])
            .arg(format!(
                "--app=file:///{}",
                page.display().to_string().replace('\\', "/")
            ))
            .spawn()
            .expect("Edge");
        let _browser = Kill(browser);
        let find = || {
            list_windows()
                .into_iter()
                .find(|w| w.title.starts_with("SPIKE"))
        };
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let info = (0..60).find_map(|_| {
            wait(250);
            find()
        });
        let info = info.expect("Fenster");
        let h = HWND(info.handle as *mut _);
        let rect = || {
            let mut r = RECT::default();
            unsafe { GetWindowRect(h, &mut r).unwrap() };
            r
        };
        let before = rect();
        let fg = unsafe { GetForegroundWindow() };
        let mut src = DockSourceForTest::new(
            WindowMatch {
                exe: info.exe.clone(),
                title: info.title.clone(),
            },
            (1280, 480),
            Duration::from_millis(50),
            None,
            Some(Edge::Bottom),
        );
        for _ in 0..8 {
            src.next_frame().unwrap();
            wait(120);
        }
        let img = src.next_frame().unwrap().image;
        println!("Bild {:?}, Lage {:?}", img.dimensions(), rect());
        assert_eq!(img.dimensions(), (1280, 480));
        // Edge dunkelt mit frischem Profil die Seite für einen Hinweis ab, auch ohne uns.
        let p = img.get_pixel(450, 450).0;
        assert!(
            p == [0x22, 0x44, 0x66, 255] || p == [14, 27, 41, 255],
            "{p:?}"
        );
        crate::dock::hit_testable(info.handle, true);
        imp::post_for_test(
            info.handle,
            &[
                (200, 120, WM_MOUSEMOVE, 0),
                (200, 120, WM_LBUTTONDOWN, 0),
                (200, 120, WM_LBUTTONUP, 0),
                (600, 200, WM_MOUSEWHEEL, (-120i16) as u16),
            ],
        );
        wait(700);
        let title = find().map(|w| w.title).unwrap_or_default();
        println!("{title}, Fokus {}", unsafe { GetForegroundWindow() } == h);
        drop(src);
        wait(400);
        let after = rect();
        unsafe {
            let _ = SetForegroundWindow(fg);
            let _ = PostMessageW(Some(h), WM_CLOSE, Default::default(), Default::default());
        }

        assert!(
            title.contains("klick=1") && title.contains("scroll=100"),
            "{title}"
        );
        assert_eq!(before, after);
    }
}
