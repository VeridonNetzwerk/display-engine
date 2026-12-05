// SPDX-License-Identifier: GPL-3.0-or-later
//! Verbindung zwischen `de.exe` und dem laufenden Programm: eine Named Pipe, je Anfrage eine
//! Zeile JSON hin und eine zurück.
//!
//! - Die Pipe ist nur für den angemeldeten Nutzer (und SYSTEM) offen und nimmt keine
//!   Verbindungen über das Netz an.
//! - Ihr Name enthält die Sitzungsnummer, damit mehrere angemeldete Nutzer sich nicht stören.
//! - Es gibt nur die Befehle in [`Request`]; das Programm führt nichts anderes aus.

use serde::{Deserialize, Serialize};

/// Längste Anfrage in Bytes.
pub const MAX_REQUEST: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    /// Displays und was sie zeigen.
    Status,
    /// Bibliothek mit Nummern.
    Library,
    /// Eintrag (Nummer, Name oder Dateipfad) auf einem Display zeigen.
    Show {
        item: String,
        #[serde(default)]
        display: Option<String>,
    },
    Brightness {
        percent: u8,
        #[serde(default)]
        display: Option<String>,
    },
    Playlists,
    PlaylistPlay {
        name: String,
        #[serde(default)]
        display: Option<String>,
    },
    PlaylistControl {
        action: PlayAction,
        #[serde(default)]
        display: Option<String>,
    },
    Profiles,
    ProfileApply {
        name: String,
    },
    /// Aktuellen Zustand aller Displays als Profil speichern.
    ProfileSave {
        name: String,
    },
    /// `None` fragt nur ab.
    Autostart {
        #[serde(default)]
        enable: Option<bool>,
    },
    /// Fenster öffnen, optional auf einer Seite.
    Open {
        #[serde(default)]
        page: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayAction {
    Next,
    Prev,
    Pause,
    Resume,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    /// Für Menschen, in der Sprache des Programms.
    pub text: String,
    /// Für Skripte.
    #[serde(default)]
    pub data: serde_json::Value,
}

impl Response {
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            data: serde_json::Value::Null,
        }
    }

    pub fn err(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
            data: serde_json::Value::Null,
        }
    }

    pub fn with_data(mut self, data: serde_json::Value) -> Self {
        self.data = data;
        self
    }
}

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("Display Engine läuft nicht")]
    NotRunning,
    #[error("Verbindung zu Display Engine: {0}")]
    Io(String),
    #[error("Unverständliche Antwort: {0}")]
    Protocol(String),
}

/// Liest eine Anfrage-Zeile. Zu lang oder kaputt → Fehlertext für die Antwort.
pub fn parse_request(line: &str) -> Result<Request, String> {
    if line.len() > MAX_REQUEST {
        return Err("Anfrage zu lang".into());
    }
    serde_json::from_str(line.trim()).map_err(|e| format!("Unbekannte Anfrage: {e}"))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::windows::io::FromRawHandle;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree,
    };
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    /// `\\.\pipe\DisplayEngine.Sitzung<n>`.
    pub fn pipe_name() -> String {
        let mut session = 0u32;
        // SAFETY: Ausgabe in eine lokale Variable.
        unsafe {
            let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut session);
        }
        format!(r"\\.\pipe\DisplayEngine.Sitzung{session}")
    }

    /// SID des Nutzers, dem dieser Prozess gehört (auch mit Adminrechten derselbe Nutzer).
    fn user_sid() -> Option<String> {
        // SAFETY: Puffer mit der von Windows genannten Größe; alle Handles werden geschlossen.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            let ok = GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut _),
                len,
                &mut len,
            );
            let _ = CloseHandle(token);
            ok.ok()?;
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s = PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
            let out = s.to_string().ok();
            let _ = LocalFree(Some(HLOCAL(s.0 as *mut _)));
            out
        }
    }

    struct Pipe(HANDLE);
    // SAFETY: Ein Pipe-Handle darf von jedem Thread benutzt werden; es gehört genau einem.
    unsafe impl Send for Pipe {}

    /// Legt eine Instanz der Pipe an: nur der eigene Nutzer und SYSTEM, nur lokal.
    fn create(name: &str, sid: &str) -> Result<Pipe, String> {
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"));
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: SDDL ist ein gültiger String; der Deskriptor wird nach dem Anlegen freigegeben.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(|e| e.to_string())?;
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: false.into(),
            };
            let h = CreateNamedPipeW(
                &HSTRING::from(name),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 * 1024,
                64 * 1024,
                0,
                Some(&sa),
            );
            let _ = LocalFree(Some(HLOCAL(sd.0)));
            if h.is_invalid() {
                return Err(windows::core::Error::from_thread().to_string());
            }
            Ok(Pipe(h))
        }
    }

    /// Startet den Server-Thread. `handle` läuft in diesem Thread und darf blockieren.
    pub fn serve(
        handle: impl Fn(Request) -> Response + Send + 'static,
    ) -> Result<std::thread::JoinHandle<()>, String> {
        let sid = user_sid().ok_or("Nutzerkennung nicht lesbar")?;
        let name = pipe_name();
        // Einmal vorab anlegen: Fehler (z. B. Name schon belegt) sofort melden.
        let first = create(&name, &sid)?;
        std::thread::Builder::new()
            .name("pipe".into())
            .spawn(move || {
                let mut pipe = Some(first);
                loop {
                    let p = match pipe.take() {
                        Some(p) => p,
                        None => match create(&name, &sid) {
                            Ok(p) => p,
                            Err(_) => {
                                std::thread::sleep(Duration::from_millis(200));
                                continue;
                            }
                        },
                    };
                    // SAFETY: gültiges Pipe-Handle; blockiert bis ein Client kommt.
                    let connected = unsafe { ConnectNamedPipe(p.0, None) };
                    let ok = match connected {
                        Ok(()) => true,
                        Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                    };
                    if ok {
                        answer(p.0, &handle);
                    }
                    // SAFETY: Handle gehört uns; danach geschlossen.
                    unsafe {
                        let _ = FlushFileBuffers(p.0);
                        let _ = DisconnectNamedPipe(p.0);
                        let _ = CloseHandle(p.0);
                    }
                }
            })
            .map_err(|e| e.to_string())
    }

    fn answer(h: HANDLE, handle: &impl Fn(Request) -> Response) {
        // SAFETY: Die Datei leiht sich das Handle nur; `forget` verhindert das Schließen.
        let file = unsafe { std::fs::File::from_raw_handle(h.0 as _) };
        let mut line = String::new();
        let read = BufReader::new((&file).take(MAX_REQUEST as u64 + 1)).read_line(&mut line);
        let resp = match read {
            Ok(_) => match parse_request(&line) {
                Ok(req) => handle(req),
                Err(e) => Response::err(e),
            },
            Err(e) => Response::err(e.to_string()),
        };
        if let Ok(mut s) = serde_json::to_string(&resp) {
            s.push('\n');
            let _ = (&file).write_all(s.as_bytes());
        }
        std::mem::forget(file);
    }

    /// Schickt eine Anfrage an das laufende Programm.
    pub fn send(req: &Request, wait: Duration) -> Result<Response, IpcError> {
        let name = pipe_name();
        let until = Instant::now() + wait;
        let mut file = loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&name)
            {
                Ok(f) => break f,
                Err(e) => {
                    let busy = e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32);
                    let missing = e.kind() == std::io::ErrorKind::NotFound;
                    if (busy || missing) && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                    return Err(if missing {
                        IpcError::NotRunning
                    } else {
                        IpcError::Io(e.to_string())
                    });
                }
            }
        };
        let mut s = serde_json::to_string(req).map_err(|e| IpcError::Protocol(e.to_string()))?;
        s.push('\n');
        file.write_all(s.as_bytes())
            .map_err(|e| IpcError::Io(e.to_string()))?;
        let mut line = String::new();
        BufReader::new(file)
            .read_line(&mut line)
            .map_err(|e| IpcError::Io(e.to_string()))?;
        serde_json::from_str(line.trim()).map_err(|e| IpcError::Protocol(e.to_string()))
    }
}

#[cfg(windows)]
pub use imp::{pipe_name, send, serve};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip() {
        let r = Request::Show {
            item: "Abend".into(),
            display: Some("2".into()),
        };
        let s = serde_json::to_string(&r).unwrap();
        assert_eq!(s, r#"{"cmd":"show","item":"Abend","display":"2"}"#);
        assert_eq!(parse_request(&s).unwrap(), r);
        assert_eq!(
            parse_request(r#"{"cmd":"playlist_control","action":"next"}"#).unwrap(),
            Request::PlaylistControl {
                action: PlayAction::Next,
                display: None
            }
        );
        assert!(parse_request(r#"{"cmd":"format_c"}"#).is_err());
        assert!(parse_request(&"x".repeat(MAX_REQUEST + 1)).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn pipe_round_trip() {
        // Eigener Name je Testlauf ist nicht nötig: der Test läuft nur, wenn kein Programm läuft.
        if send(&Request::Status, std::time::Duration::ZERO).is_ok() {
            return;
        }
        let _t = serve(|req| match req {
            Request::Status => Response::ok("läuft").with_data(serde_json::json!({"n": 1})),
            _ => Response::err("nein"),
        })
        .unwrap();
        let r = send(&Request::Status, std::time::Duration::from_secs(2)).unwrap();
        assert!(r.ok);
        assert_eq!(r.text, "läuft");
        assert_eq!(r.data["n"], 1);
        let r = send(&Request::Profiles, std::time::Duration::from_secs(2)).unwrap();
        assert!(!r.ok);
    }
}
