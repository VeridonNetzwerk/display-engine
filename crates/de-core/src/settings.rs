// SPDX-License-Identifier: GPL-3.0-or-later
//! Programmeinstellungen.

use crate::store::{self, Loaded, StoreError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Sprache der Oberfläche (dieselbe Auswahl wie bei SpeedScan Manager).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    De,
    En,
    Es,
    Fr,
    It,
    Ja,
    Ko,
    Nl,
    Pl,
    PtBr,
    Ru,
    Tr,
    ZhCn,
    ZhTw,
}

impl Language {
    /// Alle Sprachen in fester Reihenfolge (Index = Nummer in `de_ui::i18n::Lang`).
    pub const ALL: [Language; 14] = [
        Language::De,
        Language::En,
        Language::Es,
        Language::Fr,
        Language::It,
        Language::Ja,
        Language::Ko,
        Language::Nl,
        Language::Pl,
        Language::PtBr,
        Language::Ru,
        Language::Tr,
        Language::ZhCn,
        Language::ZhTw,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }

    /// Sprache zu einer Windows-Sprachkennung (LANGID, z. B. von `GetUserDefaultUILanguage`).
    /// Unbekannte Sprachen: Englisch.
    pub fn from_windows(langid: u16) -> Self {
        match (langid & 0x3ff, langid >> 10) {
            (0x07, _) => Language::De,
            (0x0a, _) => Language::Es,
            (0x0c, _) => Language::Fr,
            (0x10, _) => Language::It,
            (0x11, _) => Language::Ja,
            (0x12, _) => Language::Ko,
            (0x13, _) => Language::Nl,
            (0x15, _) => Language::Pl,
            (0x16, _) => Language::PtBr,
            (0x19, _) => Language::Ru,
            (0x1f, _) => Language::Tr,
            // Chinesisch: 0x0804 (VR China) und 0x1004 (Singapur) vereinfacht, sonst traditionell.
            (0x04, 0x02 | 0x04) => Language::ZhCn,
            (0x04, _) => Language::ZhTw,
            _ => Language::En,
        }
    }

    /// Sprache der Windows-Oberfläche.
    pub fn of_system() -> Self {
        #[cfg(windows)]
        {
            // SAFETY: Ohne Argumente.
            let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
            Self::from_windows(id)
        }
        #[cfg(not(windows))]
        Language::En
    }
}

#[cfg(test)]
mod language_tests {
    use super::Language;

    #[test]
    fn windows_language_ids() {
        assert_eq!(Language::from_windows(0x0407), Language::De);
        assert_eq!(Language::from_windows(0x0c07), Language::De);
        assert_eq!(Language::from_windows(0x0409), Language::En);
        assert_eq!(Language::from_windows(0x0416), Language::PtBr);
        assert_eq!(Language::from_windows(0x0804), Language::ZhCn);
        assert_eq!(Language::from_windows(0x0404), Language::ZhTw);
        assert_eq!(Language::from_windows(0x0c04), Language::ZhTw);
        assert_eq!(Language::from_windows(0x0418), Language::En);
    }
}

/// Aussehen des Programms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    /// Wie in Windows eingestellt (hell oder dunkel für Apps).
    System,
}

/// Woher der Ort für das Wetter kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeatherMode {
    /// Standort von Windows (wenn erlaubt), sonst der eingegebene Ort.
    #[default]
    Auto,
    /// Nur der eingegebene Ort.
    Manual,
    /// Kein Wetter, kein Abruf.
    Off,
}

/// Zuletzt benutzte Filter in „Entdecken“.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoverFilters {
    pub category: String,
    pub sub: String,
    /// Größenklasse („480x1920“, „any“), leer: alle
    pub size: String,
    pub color: String,
    /// Sprache der Themes, leer: alle
    pub language: String,
    pub sort: i32,
    pub hide_installed: bool,
}

/// Breiten der Seitenleisten in Bibliothek und „Entdecken“ (px) und eingeklappte rechte Spalte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panes {
    pub lib_right: u32,
    pub lib_filter: u32,
    pub dc_left: u32,
    pub dc_right: u32,
    pub right_collapsed: bool,
}

impl Default for Panes {
    fn default() -> Self {
        Panes {
            lib_right: 344,
            lib_filter: 200,
            dc_left: 180,
            dc_right: 300,
            right_collapsed: false,
        }
    }
}

/// Eigene Sammlung in „Entdecken“ (nur auf diesem Rechner): Name und Theme-Kennungen.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeList {
    pub name: String,
    pub ids: Vec<String>,
}

/// Ein Ort für das Wetter (aus der Ortssuche).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherPlace {
    /// Anzeigename, z. B. „Berlin, Deutschland“.
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// Zustand einer laufenden Routine.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutineState {
    /// Name der Routine.
    pub name: String,
    /// Je Display: was vorher lief (Eintrag oder Playlist, Helligkeit).
    pub before: std::collections::BTreeMap<String, crate::profiles::ProfileDisplay>,
}

/// Erlaubte Höchst-Bildraten (Bilder pro Sekunde an die Displays).
pub const FPS_CHOICES: [u32; 6] = [10, 15, 20, 24, 30, 60];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// Fenster schließen lässt das Programm im Infobereich weiterlaufen.
    pub close_to_tray: bool,
    /// Zuletzt gewähltes Display (Gerätekennung oder `virtual:<modell>`).
    pub selected_display: Option<String>,
    /// Modell des virtuellen Displays (alte Einstellung, siehe `virtual_displays`).
    pub virtual_model: String,
    /// Virtuelle Displays (Modell-IDs). `None`: eines mit `virtual_model`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub virtual_displays: Option<Vec<String>>,
    pub displays: BTreeMap<String, DisplaySettings>,
    /// Farbausgleich als Standard je Modell (Katalog-Kennung).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_colors: BTreeMap<String, ColorCorrection>,
    /// Die Einrichtung beim ersten Start ist erledigt.
    pub setup_done: bool,
    /// Größe der Oberfläche in Prozent (100, 125 oder 150).
    pub ui_size: u16,
    /// Das Tutorial wurde gezeigt oder übersprungen.
    pub tutorial_done: bool,
    /// Dasselbe für das Tutorial des Theme-Editors.
    pub editor_tutorial_done: bool,
    pub appearance: Appearance,
    /// Akzentfarbe (Index in der Farbauswahl der App; 0 = Standard).
    pub accent: u8,
    /// Höchstens so viele Bilder pro Sekunde an jedes Display (Videos, GIFs, Animationen).
    pub max_fps: u32,
    /// Videos mit Hardware-Dekodierung (Media Foundation mit Hardware-Transformationen).
    pub video_hardware: bool,
    /// Programm mit hoher Priorität laufen lassen.
    pub high_priority: bool,
    /// Lautstärke für Ton aus Themes (0–100).
    pub audio_volume: u8,
    pub audio_muted: bool,
    /// Ton stumm, solange eine andere Anwendung Ton abspielt.
    pub audio_mute_others: bool,
    /// Wetter: Ort automatisch, eingegeben oder aus.
    pub weather_mode: WeatherMode,
    /// Eingegebener Ort für das Wetter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather_place: Option<WeatherPlace>,
    /// Bibliothek und „Entdecken“: Vollansicht (ganzes Bild) statt Kacheln.
    pub library_full_view: bool,
    pub discover_full_view: bool,
    /// Kachelgröße (kleinste Kante in px) in Bibliothek und „Entdecken“.
    pub tile_size: u32,
    /// Breiten der Seitenleisten, rechte Spalte eingeklappt.
    pub panes: Panes,
    /// `None`: noch nie gefiltert, dann zeigt „Entdecken“ zuerst die eigene Displaygröße.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discover_filters: Option<DiscoverFilters>,
    /// Beim Start auf GitHub nach einer neuen Version sehen.
    pub check_updates: bool,
    /// Anonyme Zahlen (Downloads, Favoriten) an den Theme-Server senden.
    pub send_stats: bool,
    /// Zufällige Kennung dieser Installation für die anonymen Zahlen (kein Konto, kein Name).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stats_id: String,
    /// Gerade aktive Routine und was die Displays vorher gezeigt haben (zum Zurückstellen,
    /// auch nach einem Neustart des Programms).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routine_state: Option<RoutineState>,
    /// Eigene Sammlungen in „Entdecken“.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<ThemeList>,
    /// Version, deren Hinweis „Überspringen“ ausgeblendet hat.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub skipped_update: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::De,
            close_to_tray: true,
            selected_display: None,
            virtual_model: "turzx-9.2-usb".into(),
            virtual_displays: None,
            displays: BTreeMap::new(),
            model_colors: BTreeMap::new(),
            setup_done: false,
            ui_size: 125,
            tutorial_done: false,
            editor_tutorial_done: false,
            appearance: Appearance::Dark,
            accent: 0,
            max_fps: 30,
            video_hardware: false,
            high_priority: false,
            audio_volume: 80,
            audio_muted: false,
            audio_mute_others: false,
            weather_mode: WeatherMode::Auto,
            weather_place: None,
            library_full_view: false,
            discover_full_view: false,
            tile_size: 150,
            panes: Panes::default(),
            discover_filters: None,
            check_updates: true,
            collections: Vec::new(),
            routine_state: None,
            send_stats: true,
            stats_id: String::new(),
            skipped_update: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// Früher: Einbaulage (0, 90, 180 oder 270 Grad). Wird nicht mehr benutzt; die Ausrichtung
    /// ergibt sich aus dem gezeigten Inhalt. Bleibt, damit alte Einstellungen lesbar sind.
    pub rotation: u32,
    /// 0–100 %.
    pub brightness: u8,
    /// Zuletzt gezeigter Bibliothekseintrag.
    pub last_item: Option<u64>,
    /// Laufende Playlist (hat Vorrang vor `last_item`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlist: Option<u64>,
    /// Eigener Farbausgleich. `None`: Standard des Modells (falls gesetzt).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorCorrection>,
}

/// Farbausgleich in Prozent: Verstärkung je Kanal, Sättigung, Gamma und Gamma je Kanal
/// (100 = unverändert).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorCorrection {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
    pub saturation: u16,
    pub gamma: u16,
    pub red_gamma: u16,
    pub green_gamma: u16,
    pub blue_gamma: u16,
    /// Farbwärme: unter 100 kühler (weniger Rot), über 100 wärmer (weniger Blau). 40–160.
    pub warmth: u16,
    /// Farbton von Rot: über 100 mischt etwas Blau in rote Flächen (gegen „Rot wirkt orange“),
    /// unter 100 etwas Grün (gegen „Rot wirkt pink“). 70–130.
    pub red_hue: u16,
}

impl Default for ColorCorrection {
    fn default() -> Self {
        Self {
            red: 100,
            green: 100,
            blue: 100,
            saturation: 100,
            gamma: 100,
            red_gamma: 100,
            green_gamma: 100,
            blue_gamma: 100,
            warmth: 100,
            red_hue: 100,
        }
    }
}

impl ColorCorrection {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// In erlaubte Bereiche bringen (Kanäle 50–150, Sättigung 0–200, Gamma 50–200, Gamma je
    /// Kanal 70–130).
    pub fn clamped(self) -> Self {
        Self {
            red: self.red.clamp(50, 150),
            green: self.green.clamp(50, 150),
            blue: self.blue.clamp(50, 150),
            saturation: self.saturation.min(200),
            gamma: self.gamma.clamp(50, 200),
            red_gamma: self.red_gamma.clamp(70, 130),
            green_gamma: self.green_gamma.clamp(70, 130),
            blue_gamma: self.blue_gamma.clamp(70, 130),
            warmth: self.warmth.clamp(40, 160),
            red_hue: self.red_hue.clamp(70, 130),
        }
    }
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            rotation: 90,
            brightness: 80,
            last_item: None,
            playlist: None,
            color: None,
        }
    }
}

impl Settings {
    pub fn file(dir: &Path) -> PathBuf {
        dir.join("settings.toml")
    }

    pub fn load(dir: &Path) -> Loaded<Settings> {
        let mut l: Loaded<Settings> = store::load(&Self::file(dir));
        for d in l.value.displays.values_mut() {
            if ![0, 90, 180, 270].contains(&d.rotation) {
                d.rotation = 0;
            }
            d.brightness = d.brightness.min(100);
            d.color = d.color.map(ColorCorrection::clamped);
        }
        for c in l.value.model_colors.values_mut() {
            *c = c.clamped();
        }
        l.value.max_fps = l.value.max_fps.clamp(5, 60);
        l.value.audio_volume = l.value.audio_volume.min(100);
        // Wiedergabelisten gibt es in der Oberfläche nicht mehr: keine startet von selbst.
        for d in l.value.displays.values_mut() {
            d.playlist = None;
        }
        l
    }

    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&Self::file(dir), self)
    }

    /// Höchstens so viele virtuelle Displays.
    pub const MAX_VIRTUAL: usize = 4;

    /// Modell-IDs der virtuellen Displays.
    pub fn virtual_list(&self) -> Vec<String> {
        match &self.virtual_displays {
            Some(v) => v.iter().take(Self::MAX_VIRTUAL).cloned().collect(),
            None => vec![self.virtual_model.clone()],
        }
    }

    pub fn display(&self, key: &str) -> DisplaySettings {
        self.displays.get(key).cloned().unwrap_or_default()
    }

    /// Farbausgleich, der für ein Display gilt: eigener, sonst der des Modells.
    pub fn color_for(&self, key: &str, model: Option<&str>) -> ColorCorrection {
        self.display(key)
            .color
            .or_else(|| model.and_then(|m| self.model_colors.get(m).copied()))
            .unwrap_or_default()
    }

    pub fn display_mut(&mut self, key: &str) -> &mut DisplaySettings {
        self.displays.entry(key.to_string()).or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_falls_back_to_model_default() {
        let mut s = Settings::default();
        assert!(s.color_for("a", Some("m")).is_identity());
        let warm = ColorCorrection {
            blue: 80,
            ..Default::default()
        };
        s.model_colors.insert("m".into(), warm);
        // Ältere Einstellungen ohne Gamma je Kanal lesen sich als 100.
        let old: ColorCorrection = toml::from_str(
            "red = 90
gamma = 110",
        )
        .unwrap();
        assert_eq!((old.red, old.gamma, old.green_gamma), (90, 110, 100));
        assert_eq!(s.color_for("a", Some("m")), warm);
        s.display_mut("a").color = Some(ColorCorrection::default());
        assert!(s.color_for("a", Some("m")).is_identity());
        let t = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&t).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn virtual_list_falls_back_to_old_setting() {
        let mut s = Settings::default();
        assert_eq!(s.virtual_list(), ["turzx-9.2-usb"]);
        s.virtual_displays = Some(vec![]);
        assert!(s.virtual_list().is_empty());
        s.virtual_displays = Some(vec!["a".into(); 9]);
        assert_eq!(s.virtual_list().len(), Settings::MAX_VIRTUAL);
        let t: Settings = toml::from_str("virtual_model = \"x\"").unwrap();
        assert_eq!(t.virtual_list(), ["x"]);
    }
}
