// SPDX-License-Identifier: GPL-3.0-or-later
//! Texte des Installers auf Deutsch und Englisch.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);
static VERSIONS: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

pub fn set_english(en: bool) {
    ENGLISH.store(en, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Versionen für `{old}` (installiert) und `{new}` (dieser Installer).
pub fn set_versions(old: &str, new: &str) {
    if let Ok(mut v) = VERSIONS.lock() {
        *v = (old.to_string(), new.to_string());
    }
}

/// (Schlüssel, Deutsch, Englisch)
const TEXTS: &[(&str, &str, &str)] = &[
    ("w.title", "Display Engine Setup", "Display Engine Setup"),
    (
        "w.title_un",
        "Display Engine Deinstallation",
        "Display Engine Uninstall",
    ),
    ("w.version", "Version", "Version"),
    (
        "w.sandbox",
        "Testumgebung: Es wird nichts im System geändert.",
        "Test environment: nothing in the system is changed.",
    ),
    ("nav.install", "Installieren", "Install"),
    ("in.title", "Willkommen", "Welcome"),
    (
        "in.title_existing",
        "Bereits installiert",
        "Already installed",
    ),
    (
        "in.sub",
        "Richtet Display Engine auf diesem Computer ein.",
        "Sets up Display Engine on this computer.",
    ),
    (
        "in.sub_update",
        "Version {old} ist installiert. Aktualisiere auf {new} – deine Einstellungen bleiben erhalten.",
        "Version {old} is installed. Update to {new} – your settings are kept.",
    ),
    (
        "in.sub_same",
        "Version {old} ist schon installiert. Du kannst sie reparieren oder entfernen.",
        "Version {old} is already installed. You can repair or remove it.",
    ),
    (
        "in.sub_newer",
        "Eine neuere Version ({old}) ist installiert. Diese Version ist {new}.",
        "A newer version ({old}) is installed. This version is {new}.",
    ),
    ("in.uninstall", "Deinstallieren", "Uninstall"),
    ("in.dir", "Zielordner", "Destination folder"),
    (
        "in.dir_text",
        "Hier werden die Programmdateien abgelegt.",
        "The program files are placed here.",
    ),
    ("in.browse", "Durchsuchen...", "Browse..."),
    ("in.options", "Optionen", "Options"),
    (
        "in.desktop",
        "Verknüpfung auf dem Desktop",
        "Desktop shortcut",
    ),
    ("in.startmenu", "Eintrag im Startmenü", "Start menu entry"),
    (
        "in.autostart",
        "Beim Anmelden im Infobereich starten",
        "Start in the notification area at sign-in",
    ),
    (
        "in.pawnio",
        "Treiber PawnIO mitinstallieren (empfohlen)",
        "Also install the PawnIO driver (recommended)",
    ),
    (
        "in.pawnio_hint",
        "Sehr wichtig für die Funktionen des Programms: Nur damit gibt Windows CPU-Temperatur und CPU-Leistung heraus. Ohne PawnIO fehlen diese Werte in allen Themes.",
        "Very important for the program's features: only with it does Windows hand out CPU temperature and CPU power. Without PawnIO these values are missing in every theme.",
    ),
    ("in.go", "Installieren", "Install"),
    ("in.go_update", "Aktualisieren", "Update"),
    ("in.go_repair", "Reparieren", "Repair"),
    ("in.go_anyway", "Trotzdem installieren", "Install anyway"),
    (
        "done.title",
        "Installation abgeschlossen",
        "Installation complete",
    ),
    (
        "done.text",
        "Display Engine ist bereit für deine Displays.",
        "Display Engine is ready for your displays.",
    ),
    ("done.set_up", "EINGERICHTET", "SET UP"),
    (
        "done.launch",
        "Display Engine jetzt starten",
        "Start Display Engine now",
    ),
    ("done.finish", "Fertig", "Finish"),
    ("done.starting", "Wird gestartet …", "Starting …"),
    (
        "done.title_un",
        "Deinstallation abgeschlossen",
        "Uninstall complete",
    ),
    (
        "done.text_un",
        "Display Engine wurde von diesem Computer entfernt.",
        "Display Engine was removed from this computer.",
    ),
    ("done.done", "ERLEDIGT", "DONE"),
    ("row.installed", "Programm installiert", "Program installed"),
    ("row.desktop", "Desktop-Verknüpfung", "Desktop shortcut"),
    (
        "row.no_desktop",
        "Keine Desktop-Verknüpfung",
        "No desktop shortcut",
    ),
    ("row.startmenu", "Eintrag im Startmenü", "Start menu entry"),
    (
        "row.no_startmenu",
        "Kein Startmenü-Eintrag",
        "No start menu entry",
    ),
    (
        "row.autostart",
        "Autostart eingerichtet",
        "Autostart set up",
    ),
    (
        "row.autostart_detail",
        "Startet beim Anmelden im Infobereich",
        "Starts in the notification area at sign-in",
    ),
    ("row.no_autostart", "Kein Autostart", "No autostart"),
    (
        "row.pawnio_present",
        "Treiber PawnIO schon vorhanden",
        "PawnIO driver already present",
    ),
    (
        "row.pawnio_installed",
        "Treiber PawnIO installiert",
        "PawnIO driver installed",
    ),
    (
        "row.pawnio_reboot",
        "Windows möchte dafür einmal neu starten",
        "Windows wants to restart once for it",
    ),
    (
        "row.no_pawnio",
        "Treiber PawnIO nicht gewählt",
        "PawnIO driver not selected",
    ),
    (
        "row.no_pawnio_detail",
        "CPU-Temperatur und -Leistung fehlen. Nachholen in Display Engine unter Einstellungen → Sensoren.",
        "CPU temperature and power are missing. Install later in Display Engine under Settings → Sensors.",
    ),
    (
        "row.pawnio_failed",
        "Treiber PawnIO nicht installiert",
        "PawnIO driver not installed",
    ),
    (
        "row.pawnio_failed_detail",
        "CPU-Temperatur fehlt. In Display Engine unter Einstellungen → Sensoren erneut versuchen.",
        "CPU temperature is missing. Retry in Display Engine under Settings → Sensors.",
    ),
    (
        "row.files_removed",
        "Programmdateien entfernt",
        "Program files removed",
    ),
    (
        "row.links_removed",
        "Verknüpfungen entfernt",
        "Shortcuts removed",
    ),
    (
        "row.autostart_removed",
        "Autostart entfernt",
        "Autostart removed",
    ),
    (
        "row.data_removed",
        "Einstellungen gelöscht",
        "Settings deleted",
    ),
    ("row.data_kept", "Einstellungen behalten", "Settings kept"),
    (
        "row.data_kept_detail",
        "Für eine spätere Neuinstallation",
        "For a later reinstall",
    ),
    ("sup.title", "Support & Hilfe", "Support & help"),
    ("sup.sub", "Wir sind für dich da.", "We are here for you."),
    ("sup.bug", "Bug gefunden?", "Found a bug?"),
    (
        "sup.bug_text",
        "Issue auf GitHub mit Displaymodell und Fehlerbeschreibung erstellen.",
        "Open an issue on GitHub with the display model and a description of the problem.",
    ),
    (
        "sup.bug_link",
        "GitHub Issue melden →",
        "Report a GitHub issue →",
    ),
    ("sup.idea", "Verbesserungsidee?", "Got an idea?"),
    (
        "sup.idea_text",
        "Ideen und Vorschläge auf GitHub teilen.",
        "Share ideas and suggestions on GitHub.",
    ),
    ("sup.idea_link", "GitHub Feedback →", "GitHub feedback →"),
    ("sup.help", "Hilfe benötigt?", "Need help?"),
    (
        "sup.help_text",
        "In der README findest du Antworten auf häufige Fragen.",
        "The README answers common questions.",
    ),
    ("sup.help_link", "README öffnen →", "Open README →"),
    (
        "run.title",
        "Display Engine läuft gerade",
        "Display Engine is running",
    ),
    (
        "run.text",
        "Damit die Dateien ersetzt werden können, wird das Programm beendet. Ungespeicherte Änderungen im Theme-Editor gehen dabei verloren.",
        "The program will be closed so its files can be replaced. Unsaved changes in the theme editor will be lost.",
    ),
    ("run.cancel", "Abbrechen", "Cancel"),
    ("run.ok", "Beenden und fortfahren", "Close and continue"),
    ("un.bar", "Deinstallation", "Uninstall"),
    (
        "un.title",
        "Display Engine deinstallieren",
        "Uninstall Display Engine",
    ),
    (
        "un.sub",
        "Entfernt das Programm, die Verknüpfungen und den Autostart.",
        "Removes the program, the shortcuts and the autostart.",
    ),
    ("un.settings", "Einstellungen", "Settings"),
    (
        "un.settings_text",
        "Einstellungen, Playlists und Themes liegen in %AppData%.",
        "Settings, playlists and themes are stored in %AppData%.",
    ),
    (
        "un.remove_data",
        "Einstellungen, Playlists und Themes ebenfalls löschen",
        "Also delete settings, playlists and themes",
    ),
    (
        "un.better",
        "Wie können wir uns verbessern?",
        "How can we improve?",
    ),
    (
        "un.better_text",
        "Teile uns deine Ideen und Vorschläge auf GitHub mit.",
        "Share your ideas and suggestions with us on GitHub.",
    ),
    ("un.go", "Deinstallieren", "Uninstall"),
    ("un.close", "Schließen", "Close"),
    (
        "un.thanks",
        "Danke fürs Ausprobieren!",
        "Thanks for trying it!",
    ),
    (
        "un.thanks_text",
        "Sag uns auf GitHub, was wir besser machen können.",
        "Tell us on GitHub what we can do better.",
    ),
    (
        "un.confirm_title",
        "Deinstallation bestätigen",
        "Confirm uninstall",
    ),
    (
        "un.confirm_text",
        "Möchtest du Display Engine wirklich deinstallieren?",
        "Do you really want to uninstall Display Engine?",
    ),
    ("un.confirm_ok", "Ja, deinstallieren", "Yes, uninstall"),
    (
        "p.stop",
        "Display Engine wird beendet …",
        "Closing Display Engine …",
    ),
    ("p.file", "Kopiere", "Copying"),
    (
        "p.registry",
        "Eintrag unter „Apps“ …",
        "Entry under “Apps” …",
    ),
    ("p.links", "Verknüpfungen …", "Shortcuts …"),
    ("p.autostart", "Autostart …", "Autostart …"),
    (
        "p.pawnio",
        "Treiber PawnIO für CPU-Temperatur …",
        "PawnIO driver for CPU temperature …",
    ),
    ("p.done", "Fertig", "Done"),
    ("p.remove", "Entferne", "Removing"),
    ("p.data", "Lösche Einstellungen …", "Deleting settings …"),
    ("p.removed", "Entfernt", "Removed"),
    (
        "err.relative",
        "Bitte einen vollständigen Ordnerpfad angeben, z. B. C:\\Program Files\\Display Engine.",
        "Please enter a full folder path, e.g. C:\\Program Files\\Display Engine.",
    ),
    (
        "err.protected",
        "Dieser Ordner ist für Windows oder andere Programme reserviert. Bitte einen eigenen Unterordner wählen.",
        "This folder is reserved for Windows or other programs. Please choose a subfolder of its own.",
    ),
    (
        "err.notdir",
        "An diesem Ort liegt eine Datei, kein Ordner.",
        "There is a file at this location, not a folder.",
    ),
    (
        "err.notempty",
        "Der Ordner enthält schon andere Dateien. Bitte einen leeren Ordner wählen.",
        "The folder already contains other files. Please choose an empty folder.",
    ),
    (
        "err.failed",
        "Das hat nicht geklappt:",
        "That did not work:",
    ),
    (
        "err.not_installed",
        "Display Engine ist auf diesem Computer nicht installiert.",
        "Display Engine is not installed on this computer.",
    ),
    (
        "err.still_running",
        "Display Engine ließ sich nicht beenden. Bitte über das Symbol im Infobereich beenden und erneut versuchen.",
        "Display Engine could not be closed. Please exit it from its notification-area icon and try again.",
    ),
];

pub fn tr(key: &str) -> String {
    let en = english();
    let s = TEXTS
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, de, e)| if en { *e } else { *de })
        .unwrap_or(key);
    if !s.contains('{') {
        return s.to_string();
    }
    let v = VERSIONS.lock().map(|v| v.clone()).unwrap_or_default();
    s.replace("{old}", &v.0).replace("{new}", &v.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_in_the_ui_and_code_has_both_languages() {
        let sources = [
            include_str!("../ui/setup.slint"),
            include_str!("main.rs"),
            include_str!("install.rs"),
        ];
        let mut missing = Vec::new();
        for src in sources {
            for pat in ["T.tr(\"", "tr(\"", "\"p.", "\"row.", "\"err."] {
                for part in src.split(pat).skip(1) {
                    let Some(end) = part.find('"') else { continue };
                    let key = match pat.strip_prefix('"') {
                        Some(prefix) => format!("{prefix}{}", &part[..end]),
                        None => part[..end].to_string(),
                    };
                    if !key.contains('.') || key.contains(' ') || key.contains('{') {
                        continue;
                    }
                    if !TEXTS.iter().any(|(k, _, _)| *k == key) {
                        missing.push(key);
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "fehlen: {missing:?}");
        let mut keys: Vec<_> = TEXTS.iter().map(|t| t.0).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), TEXTS.len(), "doppelte Schlüssel");
    }

    #[test]
    fn versions_fill_placeholders() {
        set_versions("0.1.0", "0.2.0");
        assert!(tr("in.sub_update").contains("0.1.0") && tr("in.sub_update").contains("0.2.0"));
    }
}
