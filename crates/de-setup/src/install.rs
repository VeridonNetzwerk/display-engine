// SPDX-License-Identifier: GPL-3.0-or-later
//! Installieren und Entfernen, ohne Oberfläche.
//!
//! Was der Installer anlegt (und der Deinstaller wieder entfernt):
//! - die Dateien aus [`crate::pack::FILES`] im Zielordner (Standard `C:\Program Files\Display Engine`),
//! - den Eintrag unter „Apps“ (`HKLM\…\Uninstall\DisplayEngine`),
//! - auf Wunsch Verknüpfungen auf dem öffentlichen Desktop und im Startmenü für alle Nutzer,
//! - auf Wunsch die Autostart-Aufgabe der App ([`de_core::autostart`]).
//!
//! Außerdem installiert er den Treiber PawnIO (offizielles Setup, liegt als
//! `PawnIO_setup.exe` im Programmordner), falls er fehlt oder älter als 2.0 ist. Display Engine
//! liest damit CPU-Temperatur und -Leistung. Der Deinstaller lässt PawnIO stehen, weil andere
//! Programme ihn auch nutzen können; entfernen lässt er sich unter „Apps“.
//!
//! Einstellungen und Themes in `%APPDATA%\Display Engine` (und der Browser-Speicher in
//! `%LOCALAPPDATA%\Display Engine`) legt erst die App an. Der Deinstaller löscht sie nur, wenn
//! man das ausdrücklich auswählt.

use std::path::{Path, PathBuf};

use crate::pack;
#[cfg(windows)]
use crate::sys::{self, Folder, Hive, Val};

pub const PRODUCT: &str = "Display Engine";
pub const PUBLISHER: &str = "VeridonNetzwerk";
pub const URL: &str = "https://github.com/VeridonNetzwerk/display-engine";
pub const APP_EXE: &str = "display-engine.exe";
pub const UNINSTALL_EXE: &str = "uninstall.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DisplayEngine";
/// Offizielles Setup des Treibers PawnIO (im Paket, siehe `tools/build-installer.ps1`).
pub const PAWNIO_SETUP: &str = "PawnIO_setup.exe";
const PAWNIO_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO";

/// Was mit dem Treiber PawnIO passiert ist.
#[derive(Debug, Clone, PartialEq)]
pub enum Pawnio {
    /// War schon da (Version).
    Present(String),
    /// Neu installiert; `reboot`: Windows will einen Neustart.
    Installed { reboot: bool },
    /// Ging nicht; Display Engine läuft trotzdem, nur ohne CPU-Temperatur.
    Failed(String),
    /// Nicht gewählt.
    NotWanted,
    /// Testumgebung: nichts am System geändert.
    Skipped,
}

/// Reicht die installierte PawnIO-Version (`DisplayVersion`)? Die eingebetteten Module
/// brauchen Version 2.
pub fn pawnio_ok(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|m| m.trim().parse::<u32>().ok())
        .is_some_and(|m| m >= 2)
}

/// Installiert PawnIO, falls nötig. Fehler brechen die Installation nicht ab.
#[cfg(windows)]
fn ensure_pawnio(dir: &Path, wanted: bool, p: &Places) -> Pawnio {
    if p.sandbox.is_some() {
        return Pawnio::Skipped;
    }
    if let Some(v) = sys::reg_read(Hive::Machine, PAWNIO_KEY, "DisplayVersion")
        && pawnio_ok(&v)
    {
        return Pawnio::Present(v);
    }
    if !wanted {
        return Pawnio::NotWanted;
    }
    let setup = dir.join(PAWNIO_SETUP);
    if !setup.is_file() {
        return Pawnio::Failed(format!("{PAWNIO_SETUP} fehlt"));
    }
    // Schalter wie bei anderen Programmen, die PawnIO mitbringen (z. B. ZenTimings).
    match std::process::Command::new(&setup)
        .args(["-install", "-silent"])
        .current_dir(dir)
        .status()
    {
        Ok(s) if s.code() == Some(0) => Pawnio::Installed { reboot: false },
        Ok(s) if s.code() == Some(3010) => Pawnio::Installed { reboot: true },
        Ok(s) => Pawnio::Failed(format!("Code {}", s.code().unwrap_or(-1))),
        Err(e) => Pawnio::Failed(e.to_string()),
    }
}

/// Wo Dateien, Verknüpfungen und Einträge landen.
#[derive(Debug, Clone)]
pub struct Places {
    #[cfg(windows)]
    pub hive: Hive,
    pub uninstall_key: String,
    pub default_dir: PathBuf,
    pub desktop: PathBuf,
    pub programs: PathBuf,
    /// Ordner mit Einstellungen und Zwischenspeicher der App.
    pub data: Vec<PathBuf>,
    /// Testumgebung: kein Autostart über die Aufgabenplanung, kein Start der App.
    pub sandbox: Option<PathBuf>,
}

impl Places {
    /// Echte Orte für alle Nutzer.
    #[cfg(windows)]
    pub fn system() -> Self {
        let f = |x| sys::folder(x).unwrap_or_default();
        Self {
            hive: Hive::Machine,
            uninstall_key: UNINSTALL_KEY.into(),
            default_dir: f(Folder::ProgramFiles).join(PRODUCT),
            desktop: f(Folder::PublicDesktop),
            programs: f(Folder::CommonPrograms),
            data: vec![
                f(Folder::RoamingAppData).join(PRODUCT),
                f(Folder::LocalAppData).join(PRODUCT),
            ],
            sandbox: None,
        }
    }

    /// Alles unter `root` und in `HKCU`, für Tests und Bildschirmfotos (Debug-Builds mit
    /// `DE_SETUP_SANDBOX`).
    pub fn sandbox(root: &Path, key: &str) -> Self {
        Self {
            #[cfg(windows)]
            hive: Hive::User,
            uninstall_key: format!(r"Software\DisplayEngineSetupTest\{key}"),
            default_dir: root.join("Programme").join(PRODUCT),
            desktop: root.join("Desktop"),
            programs: root.join("Startmenü"),
            data: vec![root.join("AppData").join(PRODUCT)],
            sandbox: Some(root.to_path_buf()),
        }
    }

    pub fn desktop_link(&self) -> PathBuf {
        self.desktop.join(format!("{PRODUCT}.lnk"))
    }

    pub fn programs_link(&self) -> PathBuf {
        self.programs.join(format!("{PRODUCT}.lnk"))
    }

    fn autostart_marker(&self) -> Option<PathBuf> {
        self.sandbox.as_ref().map(|r| r.join("autostart.txt"))
    }
}

/// Vergleichbare Form eines Pfads: Kleinbuchstaben, `\`, ohne `\` am Ende.
pub fn norm(p: &Path) -> String {
    let s = p.display().to_string().replace('/', "\\").to_lowercase();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.trim_end_matches('\\').to_string()
}

/// Vorhandene Installation.
#[derive(Debug, Clone, PartialEq)]
pub struct Existing {
    pub dir: PathBuf,
    pub version: String,
}

#[cfg(windows)]
pub fn existing(p: &Places) -> Option<Existing> {
    let dir = PathBuf::from(sys::reg_read(p.hive, &p.uninstall_key, "InstallLocation")?);
    if !dir.join(APP_EXE).is_file() {
        return None;
    }
    let version = sys::reg_read(p.hive, &p.uninstall_key, "DisplayVersion").unwrap_or_default();
    Some(Existing { dir, version })
}

/// Warum ein Zielordner nicht geht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirProblem {
    /// Kein vollständiger Pfad.
    Relative,
    /// Laufwerk, Windows-, Programm- oder Benutzerordner selbst.
    Protected,
    /// Eine Datei statt eines Ordners.
    NotDir,
    /// Enthält schon andere Dateien.
    NotEmpty,
}

fn protected_dirs(p: &Places) -> Vec<String> {
    let mut v: Vec<String> = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(|x| norm(Path::new(&x)))
    .collect();
    v.push(norm(&p.desktop));
    v.push(norm(&p.programs));
    if let Some(parent) = p.default_dir.parent() {
        v.push(norm(parent));
    }
    v
}

/// Prüft den Zielordner. Ein vorhandener Ordner muss leer sein oder schon Display Engine
/// enthalten (Aktualisieren).
pub fn check_dir(dir: &Path, p: &Places) -> Result<(), DirProblem> {
    if !dir.is_absolute() {
        return Err(DirProblem::Relative);
    }
    let n = norm(dir);
    // Laufwerk („c:“) oder Freigabe ohne Unterordner.
    if dir.parent().is_none() || n.len() <= 3 || n.matches('\\').count() < 1 {
        return Err(DirProblem::Protected);
    }
    let windows = std::env::var_os("SystemRoot").map(|x| norm(Path::new(&x)));
    if protected_dirs(p).contains(&n) || windows.is_some_and(|w| n.starts_with(&format!("{w}\\"))) {
        return Err(DirProblem::Protected);
    }
    if dir.exists() {
        if !dir.is_dir() {
            return Err(DirProblem::NotDir);
        }
        let empty = std::fs::read_dir(dir)
            .map(|mut r| r.next().is_none())
            .unwrap_or(false);
        if !empty && !dir.join(APP_EXE).is_file() {
            return Err(DirProblem::NotEmpty);
        }
    }
    Ok(())
}

/// Auswahl im Installer.
#[derive(Debug, Clone)]
pub struct Options {
    pub dir: PathBuf,
    pub desktop: bool,
    pub start_menu: bool,
    pub autostart: bool,
    /// Treiber PawnIO mitinstallieren (falls er fehlt).
    pub pawnio: bool,
}

/// Fortschritt: Anteil 0–1, Schlüssel des Texts, Zusatz (z. B. Dateiname).
pub type Progress<'a> = &'a mut dyn FnMut(f32, &'static str, &str);

/// Installiert oder aktualisiert.
#[cfg(windows)]
pub fn install(
    payload: &[u8],
    o: &Options,
    p: &Places,
    progress: Progress,
) -> Result<Pawnio, String> {
    let files = pack::list(payload)?;
    if !files.iter().any(|f| f.name == APP_EXE) {
        return Err("Das Paket enthält das Programm nicht.".into());
    }
    std::fs::create_dir_all(&o.dir).map_err(|e| format!("{}: {e}", o.dir.display()))?;
    let total: u64 = files.iter().map(|f| f.size).sum::<u64>().max(1);
    let mut done = 0u64;
    for f in &files {
        progress(0.05 + 0.75 * done as f32 / total as f32, "p.file", &f.name);
        let data = pack::unpack(f)?;
        let dest = o.dir.join(&f.name);
        let tmp = o.dir.join(format!("{}.neu", f.name));
        std::fs::write(&tmp, &data).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{}: {e}", dest.display()));
        }
        done += f.size;
    }

    progress(0.82, "p.registry", "");
    let dir = o.dir.display().to_string();
    let app = o.dir.join(APP_EXE);
    let size_kb = (total / 1024).min(u32::MAX as u64) as u32;
    sys::reg_write(
        p.hive,
        &p.uninstall_key,
        &[
            ("DisplayName", Val::Str(PRODUCT)),
            ("DisplayVersion", Val::Str(VERSION)),
            ("Publisher", Val::Str(PUBLISHER)),
            ("InstallLocation", Val::Str(&dir)),
            ("DisplayIcon", Val::Str(&format!("{},0", app.display()))),
            (
                "UninstallString",
                Val::Str(&format!("\"{}\"", o.dir.join(UNINSTALL_EXE).display())),
            ),
            ("URLInfoAbout", Val::Str(URL)),
            ("HelpLink", Val::Str(&format!("{URL}/issues"))),
            ("NoModify", Val::Dword(1)),
            ("NoRepair", Val::Dword(1)),
            ("EstimatedSize", Val::Dword(size_kb)),
        ],
    )?;

    progress(0.88, "p.links", "");
    let desc = "Display Engine";
    for (want, lnk) in [
        (o.desktop, p.desktop_link()),
        (o.start_menu, p.programs_link()),
    ] {
        if want {
            if let Some(parent) = lnk.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            sys::shortcut(&lnk, &app, desc)?;
        } else if lnk.exists() {
            std::fs::remove_file(&lnk).map_err(|e| format!("{}: {e}", lnk.display()))?;
        }
    }

    progress(0.94, "p.autostart", "");
    match p.autostart_marker() {
        Some(m) if o.autostart => {
            std::fs::write(&m, app.display().to_string()).map_err(|e| e.to_string())?
        }
        Some(m) => {
            let _ = std::fs::remove_file(m);
        }
        None if o.autostart => {
            de_core::autostart::enable(&app).map_err(|e| format!("Autostart: {e}"))?
        }
        None => de_core::autostart::disable().map_err(|e| format!("Autostart: {e}"))?,
    }
    progress(0.96, "p.pawnio", "");
    let pawnio = ensure_pawnio(&o.dir, o.pawnio, p);
    progress(1.0, "p.done", "");
    Ok(pawnio)
}

/// Entfernt die Installation in `dir`. `Ok(true)`: Das laufende Programm liegt selbst dort und
/// muss nach dem Beenden gelöscht werden ([`sys::delete_self_later`]).
#[cfg(windows)]
pub fn uninstall(
    dir: &Path,
    keep_data: bool,
    p: &Places,
    progress: Progress,
) -> Result<bool, String> {
    progress(0.1, "p.autostart", "");
    match p.autostart_marker() {
        Some(m) => {
            let _ = std::fs::remove_file(m);
        }
        None => de_core::autostart::disable().map_err(|e| format!("Autostart: {e}"))?,
    }

    progress(0.25, "p.links", "");
    for lnk in [p.desktop_link(), p.programs_link()] {
        if lnk.exists() {
            std::fs::remove_file(&lnk).map_err(|e| format!("{}: {e}", lnk.display()))?;
        }
    }

    let me = std::env::current_exe().ok().map(|e| norm(&e));
    let mut self_delete = false;
    for (i, name) in pack::FILES.iter().enumerate() {
        progress(
            0.3 + 0.4 * i as f32 / pack::FILES.len() as f32,
            "p.remove",
            name,
        );
        let f = dir.join(name);
        if me.as_deref() == Some(norm(&f).as_str()) {
            self_delete = true;
            continue;
        }
        if f.exists() {
            std::fs::remove_file(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        }
        let _ = std::fs::remove_file(dir.join(format!("{name}.neu")));
    }

    progress(0.75, "p.registry", "");
    sys::reg_delete(p.hive, &p.uninstall_key)?;

    if !keep_data {
        progress(0.85, "p.data", "");
        for d in &p.data {
            if d.exists() {
                std::fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
        }
    }
    // Nur wenn leer; fremde Dateien bleiben liegen.
    let _ = std::fs::remove_dir(dir);
    progress(1.0, "p.removed", "");
    Ok(self_delete)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("de-setup-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn payload() -> Vec<u8> {
        pack::pack(&[
            ("display-engine.exe".into(), b"app".to_vec()),
            ("de.exe".into(), b"cli".to_vec()),
            ("uninstall.exe".into(), b"weg".to_vec()),
            ("LICENSE.txt".into(), b"GPL".to_vec()),
        ])
    }

    #[test]
    fn pawnio_versions() {
        assert!(pawnio_ok("2.2.0"));
        assert!(pawnio_ok("10.0"));
        assert!(!pawnio_ok("1.0.3"));
        assert!(!pawnio_ok(""));
    }

    #[test]
    fn install_update_and_uninstall_in_sandbox() {
        let root = temp("full");
        let p = Places::sandbox(&root, &format!("t{}", std::process::id()));
        let o = Options {
            dir: p.default_dir.clone(),
            desktop: true,
            start_menu: true,
            autostart: true,
            pawnio: true,
        };
        let mut steps = Vec::new();
        let r = install(&payload(), &o, &p, &mut |f, k, _| steps.push((f, k))).unwrap();
        assert_eq!(r, Pawnio::Skipped, "Testumgebung ändert nichts am System");
        assert_eq!(steps.last().unwrap().1, "p.done");
        assert!(
            steps.windows(2).all(|w| w[0].0 <= w[1].0),
            "Fortschritt steigt"
        );
        assert_eq!(std::fs::read(o.dir.join("de.exe")).unwrap(), b"cli");
        assert!(p.desktop_link().is_file() && p.programs_link().is_file());
        assert!(root.join("autostart.txt").is_file());
        let e = existing(&p).unwrap();
        assert_eq!((norm(&e.dir), e.version.as_str()), (norm(&o.dir), VERSION));
        assert!(
            sys::reg_read(p.hive, &p.uninstall_key, "UninstallString")
                .unwrap()
                .ends_with("uninstall.exe\"")
        );

        // Aktualisieren ohne Desktop-Verknüpfung und Autostart.
        let o2 = Options {
            desktop: false,
            autostart: false,
            ..o.clone()
        };
        assert_eq!(check_dir(&o.dir, &p), Ok(()));
        install(&payload(), &o2, &p, &mut |_, _, _| {}).unwrap();
        assert!(!p.desktop_link().exists() && p.programs_link().is_file());
        assert!(!root.join("autostart.txt").exists());

        // Eigene Datei im Ordner und Daten der App.
        std::fs::write(o.dir.join("eigene.txt"), b"x").unwrap();
        std::fs::create_dir_all(&p.data[0]).unwrap();
        std::fs::write(p.data[0].join("settings.toml"), b"x").unwrap();
        assert!(!uninstall(&o.dir, true, &p, &mut |_, _, _| {}).unwrap());
        assert!(!o.dir.join("display-engine.exe").exists() && !o.dir.join("LICENSE.txt").exists());
        assert!(o.dir.join("eigene.txt").exists(), "Fremde Dateien bleiben");
        assert!(p.data[0].join("settings.toml").exists(), "Daten behalten");
        assert!(!p.programs_link().exists());
        assert_eq!(existing(&p), None);
        assert_eq!(sys::reg_read(p.hive, &p.uninstall_key, "DisplayName"), None);

        // Noch einmal, diesmal mit Daten.
        std::fs::remove_file(o.dir.join("eigene.txt")).unwrap();
        install(&payload(), &o, &p, &mut |_, _, _| {}).unwrap();
        uninstall(&o.dir, false, &p, &mut |_, _, _| {}).unwrap();
        assert!(!p.data[0].exists());
        assert!(!o.dir.exists(), "Leerer Ordner wird entfernt");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn check_dir_rejects_roots_system_and_foreign_folders() {
        let root = temp("check");
        let p = Places::sandbox(&root, "check");
        assert_eq!(
            check_dir(Path::new("Display Engine"), &p),
            Err(DirProblem::Relative)
        );
        assert_eq!(check_dir(Path::new("C:\\"), &p), Err(DirProblem::Protected));
        if let Some(w) = std::env::var_os("SystemRoot") {
            let w = PathBuf::from(w);
            assert_eq!(check_dir(&w, &p), Err(DirProblem::Protected));
            assert_eq!(
                check_dir(&w.join("System32").join("x"), &p),
                Err(DirProblem::Protected)
            );
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            assert_eq!(check_dir(Path::new(&pf), &p), Err(DirProblem::Protected));
        }
        assert_eq!(check_dir(&p.desktop, &p), Err(DirProblem::Protected));
        let full = root.join("voll");
        std::fs::create_dir_all(&full).unwrap();
        std::fs::write(full.join("brief.docx"), b"x").unwrap();
        assert_eq!(check_dir(&full, &p), Err(DirProblem::NotEmpty));
        assert_eq!(
            check_dir(&full.join("brief.docx"), &p),
            Err(DirProblem::NotDir)
        );
        assert_eq!(
            check_dir(&root.join("neu").join("Display Engine"), &p),
            Ok(())
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn install_rejects_payload_without_app() {
        let root = temp("noapp");
        let p = Places::sandbox(&root, "noapp");
        let o = Options {
            dir: p.default_dir.clone(),
            desktop: false,
            start_menu: false,
            autostart: false,
            pawnio: false,
        };
        assert!(install(&[], &o, &p, &mut |_, _, _| {}).is_err());
        assert!(!o.dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn norm_ignores_case_slashes_and_trailing_separator() {
        assert_eq!(
            norm(Path::new(r"C:/Program Files/Display Engine\")),
            r"c:\program files\display engine"
        );
        assert_eq!(norm(Path::new(r"\\?\C:\A")), r"c:\a");
    }
}
