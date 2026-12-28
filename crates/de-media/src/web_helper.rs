// SPDX-License-Identifier: GPL-3.0-or-later
//! Browser helper without admin rights.
//!
//! Display Engine runs with admin rights. Web pages execute foreign JavaScript and must not receive
//! these rights. Therefore an elevated Display Engine starts the browser in its own process
//! (`display-engine.exe --web-helper <pipe>`) with the normal rights of the logged-in user: started
//! via Windows Explorer, as Microsoft recommends for this case. The images come back over a named
//! pipe that only the user, SYSTEM and administrators may open.
//!
//! If Display Engine itself runs without admin rights, the browser starts in the process as before.

use image::RgbaImage;
use std::io::{self, Read, Write};

/// Messages over the pipe. All numbers little-endian.
///
/// Parent process → helper, once: `w u32, h u32, takt_ms u32, len u32, adresse (UTF-8)`. Helper →
/// parent process, repeatedly: `0 u8, w u32, h u32, RGBA` or `1 u8, len u32, Text`.
pub mod proto {
    use super::*;

    /// Longest address and longest error message that are accepted.
    pub const MAX_URL: u32 = 16 * 1024;
    pub const MAX_TEXT: u32 = 4 * 1024;
    /// Largest image page from the helper. Displays are considerably smaller.
    pub const MAX_SIDE: u32 = 4096;

    #[derive(Debug, Clone, PartialEq)]
    pub struct Config {
        pub url: String,
        pub size: (u32, u32),
        pub interval_ms: u32,
    }

    fn u32_of(r: &mut impl Read) -> io::Result<u32> {
        let mut b = [0u8; 4];
        r.read_exact(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    fn bad(msg: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
    }

    pub fn write_config(w: &mut impl Write, c: &Config) -> io::Result<()> {
        let url = c.url.as_bytes();
        if url.len() > MAX_URL as usize {
            return Err(bad("Adresse zu lang"));
        }
        w.write_all(&c.size.0.to_le_bytes())?;
        w.write_all(&c.size.1.to_le_bytes())?;
        w.write_all(&c.interval_ms.to_le_bytes())?;
        w.write_all(&(url.len() as u32).to_le_bytes())?;
        w.write_all(url)?;
        w.flush()
    }

    pub fn read_config(r: &mut impl Read) -> io::Result<Config> {
        let w = u32_of(r)?;
        let h = u32_of(r)?;
        let interval_ms = u32_of(r)?;
        let len = u32_of(r)?;
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || len > MAX_URL {
            return Err(bad("ungültige Einstellung"));
        }
        let mut url = vec![0u8; len as usize];
        r.read_exact(&mut url)?;
        let url = String::from_utf8(url).map_err(|_| bad("Adresse ist kein UTF-8"))?;
        Ok(Config {
            url,
            size: (w, h),
            interval_ms,
        })
    }

    pub fn write_frame(w: &mut impl Write, img: &RgbaImage) -> io::Result<()> {
        w.write_all(&[0])?;
        w.write_all(&img.width().to_le_bytes())?;
        w.write_all(&img.height().to_le_bytes())?;
        w.write_all(img.as_raw())?;
        w.flush()
    }

    pub fn write_error(w: &mut impl Write, msg: &str) -> io::Result<()> {
        let b = msg.as_bytes();
        let b = &b[..b.len().min(MAX_TEXT as usize)];
        w.write_all(&[1])?;
        w.write_all(&(b.len() as u32).to_le_bytes())?;
        w.write_all(b)?;
        w.flush()
    }

    /// Reads the next message from the helper: an image or an error message.
    pub fn read_message(r: &mut impl Read) -> io::Result<Result<RgbaImage, String>> {
        let mut tag = [0u8; 1];
        r.read_exact(&mut tag)?;
        match tag[0] {
            0 => {
                let w = u32_of(r)?;
                let h = u32_of(r)?;
                if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
                    return Err(bad("ungültige Bildgröße"));
                }
                let mut buf = vec![0u8; (w * h * 4) as usize];
                r.read_exact(&mut buf)?;
                Ok(Ok(
                    RgbaImage::from_raw(w, h, buf).ok_or_else(|| bad("Bild"))?
                ))
            }
            1 => {
                let len = u32_of(r)?;
                if len > MAX_TEXT {
                    return Err(bad("Meldung zu lang"));
                }
                let mut b = vec![0u8; len as usize];
                r.read_exact(&mut b)?;
                Ok(Err(String::from_utf8_lossy(&b).into_owned()))
            }
            _ => Err(bad("unbekannte Nachricht")),
        }
    }
}

#[cfg(windows)]
pub use imp::{helper_main, spawn, wanted};

#[cfg(windows)]
mod imp {
    use super::proto;
    use image::RgbaImage;
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;
    use std::sync::mpsc::SyncSender;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Security::Authorization::*;
    use windows::Win32::Security::Cryptography::*;
    use windows::Win32::Security::*;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Pipes::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::*;
    use windows::core::{BSTR, HSTRING, Interface, PWSTR};

    type Tx = SyncSender<Result<RgbaImage, String>>;

    /// Use helper? Yes, if Display Engine runs elevated (the normal case) or
    /// `DISPLAY_ENGINE_WEB_HELPER=1` is set (for trying it out without admin rights).
    pub fn wanted() -> bool {
        std::env::var("DISPLAY_ENGINE_WEB_HELPER").is_ok_and(|v| v == "1") || is_elevated()
    }

    fn is_elevated() -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut e = TOKEN_ELEVATION::default();
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut e as *mut _ as *mut _),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && e.TokenIsElevated != 0
        }
    }

    /// SID of the logged-in user as text (`S-1-5-21-…`).
    fn user_sid() -> Result<String, String> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
                .map_err(|e| e.message())?;
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            let r = GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut _),
                len,
                &mut len,
            );
            let _ = CloseHandle(token);
            r.map_err(|e| e.message())?;
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s = PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut s).map_err(|e| e.message())?;
            let out = s.to_string().map_err(|e| e.to_string());
            let _ = LocalFree(Some(HLOCAL(s.0 as *mut _)));
            out
        }
    }

    fn random_hex() -> String {
        let mut b = [0u8; 16];
        unsafe {
            let _ = BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
        }
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Creates the pipe: only one connection, access only for user, SYSTEM and administrators,
    /// integrity level "medium", so that the helper may open it without admin rights.
    fn create_pipe(name: &str) -> Result<HANDLE, String> {
        let sddl = format!(
            "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{})S:(ML;;NW;;;ME)",
            user_sid()?
        );
        unsafe {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(|e| e.message())?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: false.into(),
            };
            let h = CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                1 << 20,
                1 << 16,
                0,
                Some(&sa),
            );
            let _ = LocalFree(Some(HLOCAL(sd.0)));
            if h == INVALID_HANDLE_VALUE {
                return Err(windows::core::Error::from_thread().message());
            }
            Ok(h)
        }
    }

    /// Waits up to `limit` for the helper and then switches the pipe to blocking.
    fn wait_connect(h: HANDLE, limit: Duration) -> Result<(), String> {
        let start = Instant::now();
        loop {
            let r = unsafe { ConnectNamedPipe(h, None) };
            let err = unsafe { GetLastError() };
            if r.is_ok() || err == ERROR_PIPE_CONNECTED {
                break;
            }
            if err != ERROR_PIPE_LISTENING {
                return Err(windows::core::Error::from(err.to_hresult()).message());
            }
            if start.elapsed() > limit {
                return Err("Der Browser-Helfer hat sich nicht gemeldet.".into());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let mode = PIPE_READMODE_BYTE | PIPE_WAIT;
        unsafe { SetNamedPipeHandleState(h, Some(&mode), None, None) }.map_err(|e| e.message())
    }

    /// Starts a program via Explorer, i.e. with the normal rights of the user. Path per Raymond
    /// Chen, "How can I launch an unelevated process from my elevated process".
    fn launch_unelevated(file: &str, args: &str) -> Result<(), String> {
        let file = file.to_string();
        let args = args.to_string();
        let dir = std::path::Path::new(&file)
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Own thread, because COM needs an STA here.
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let r = (|| -> windows::core::Result<()> {
                let shell: IShellWindows =
                    CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
                let loc = VARIANT::from(CSIDL_DESKTOP as i32);
                let root = VARIANT::default();
                let mut hwnd = 0i32;
                let disp =
                    shell.FindWindowSW(&loc, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
                let sp: windows::Win32::System::Com::IServiceProvider = disp.cast()?;
                let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
                let view = browser.QueryActiveShellView()?;
                let bg: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
                let folder: IShellFolderViewDual = bg.cast()?;
                let app: IShellDispatch2 = folder.Application()?.cast()?;
                app.ShellExecute(
                    &BSTR::from(file.as_str()),
                    &VARIANT::from(BSTR::from(args.as_str())),
                    &VARIANT::from(BSTR::from(dir.as_str())),
                    &VARIANT::from(BSTR::from("open")),
                    &VARIANT::from(0i32),
                )
            })();
            CoUninitialize();
            r.map_err(|e| {
                format!(
                    "Der Browser-Helfer ließ sich nicht ohne Adminrechte starten ({}). \
                     Läuft der Windows-Explorer?",
                    e.message()
                )
            })
        })
        .join()
        .map_err(|_| "Browser-Helfer: interner Fehler".to_string())?
    }

    /// Starts the helper and a read thread that passes its images to `tx`.
    pub fn spawn(url: String, size: (u32, u32), interval: Duration, tx: Tx) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let name = format!(
            r"\\.\pipe\DisplayEngineWeb-{}-{}",
            std::process::id(),
            random_hex()
        );
        let pipe = create_pipe(&name)?;
        // From here on the handle of the file belongs to it and is closed with it.
        let mut file = unsafe { File::from_raw_handle(pipe.0) };
        launch_unelevated(&exe.to_string_lossy(), &format!("--web-helper {name}"))?;
        // HANDLE is not Send; pass it as a number to the read thread.
        let raw = pipe.0 as isize;
        std::thread::Builder::new()
            .name("web-pipe".into())
            .spawn(move || {
                if let Err(e) = wait_connect(HANDLE(raw as *mut _), Duration::from_secs(15)) {
                    let _ = tx.send(Err(e));
                    return;
                }
                let cfg = proto::Config {
                    url,
                    size,
                    interval_ms: interval.as_millis().min(u32::MAX as u128) as u32,
                };
                if proto::write_config(&mut file, &cfg).is_err() {
                    let _ = tx.send(Err("Browser-Helfer beendet".into()));
                    return;
                }
                let mut reader = std::io::BufReader::with_capacity(1 << 20, file);
                loop {
                    match proto::read_message(&mut reader) {
                        Ok(msg) => {
                            if tx.send(msg).is_err() {
                                // Nobody reads anymore: close the pipe, the helper terminates
                                // itself.
                                return;
                            }
                        }
                        Err(_) => {
                            let _ = tx.send(Err("Browser-Helfer beendet".into()));
                            return;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Entry point of the helper process. Returns the exit code.
    pub fn helper_main(pipe: &str) -> i32 {
        if !pipe.starts_with(r"\\.\pipe\DisplayEngineWeb-") {
            return 2;
        }
        let Ok(mut file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(pipe)
        else {
            return 3;
        };
        let Ok(cfg) = proto::read_config(&mut file) else {
            return 4;
        };
        let interval = Duration::from_millis(cfg.interval_ms.max(100) as u64);
        let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
        crate::web::run_browser(&cfg.url, cfg.size, interval, &mut |msg| match msg {
            Ok(img) => proto::write_frame(&mut out, &img).is_ok(),
            Err(e) => proto::write_error(&mut out, &e).is_ok(),
        });
        0
    }
}

#[cfg(test)]
mod tests {
    use super::proto::*;
    use image::Rgba;
    use std::io::Cursor;

    #[test]
    fn config_round_trip() {
        let c = Config {
            url: "file:///C:/Mein%20Ordner/uhr.html".into(),
            size: (1920, 462),
            interval_ms: 200,
        };
        let mut b = Vec::new();
        write_config(&mut b, &c).unwrap();
        assert_eq!(read_config(&mut Cursor::new(b)).unwrap(), c);
    }

    #[test]
    fn frames_and_errors_round_trip() {
        let img = image::RgbaImage::from_pixel(3, 2, Rgba([1, 2, 3, 255]));
        let mut b = Vec::new();
        write_frame(&mut b, &img).unwrap();
        write_error(&mut b, "Seite nicht erreichbar").unwrap();
        let mut r = Cursor::new(b);
        assert_eq!(read_message(&mut r).unwrap(), Ok(img));
        assert_eq!(
            read_message(&mut r).unwrap(),
            Err("Seite nicht erreichbar".to_string())
        );
        assert!(read_message(&mut r).is_err(), "Ende der Daten");
    }

    #[test]
    fn rejects_oversized_or_unknown_messages() {
        // Huge image: must not request memory.
        let mut b = vec![0u8];
        b.extend(100_000u32.to_le_bytes());
        b.extend(100_000u32.to_le_bytes());
        assert!(read_message(&mut Cursor::new(b)).is_err());
        // Unknown message.
        assert!(read_message(&mut Cursor::new(vec![7u8])).is_err());
        // Address too long.
        let mut c = Vec::new();
        for v in [100u32, 100, 200, MAX_URL + 1] {
            c.extend(v.to_le_bytes());
        }
        assert!(read_config(&mut Cursor::new(c)).is_err());
    }
}
