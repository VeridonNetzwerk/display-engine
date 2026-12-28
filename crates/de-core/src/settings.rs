// SPDX-License-Identifier: GPL-3.0-or-later
//! Program settings.

use crate::store::{self, Loaded, StoreError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Language of the UI (same selection as in SpeedScan Manager).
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
    /// All languages in fixed order (index = number in `de_ui::i18n::Lang`).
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

    /// Language to a Windows language identifier (LANGID, e.g. from `GetUserDefaultUILanguage`).
    /// Unknown languages: English.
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
            // Chinese: 0x0804 (PRC) and 0x1004 (Singapore) simplified, otherwise traditional.
            (0x04, 0x02 | 0x04) => Language::ZhCn,
            (0x04, _) => Language::ZhTw,
            _ => Language::En,
        }
    }

    /// Language of the Windows UI.
    pub fn of_system() -> Self {
        #[cfg(windows)]
        {
            // SAFETY: Without arguments.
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

/// Appearance of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Dark,
    Light,
    /// As set in Windows (light or dark for apps).
    #[default]
    System,
}

/// Where the location for the weather comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeatherMode {
    /// Windows location (if allowed), otherwise the entered location.
    #[default]
    Auto,
    /// Only the entered location.
    Manual,
    /// No weather, no retrieval.
    Off,
}

/// Last used filters in "Discover".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscoverFilters {
    pub category: String,
    pub sub: String,
    /// Size class ("480x1920", "any"), empty: all
    pub size: String,
    pub color: String,
    /// Language of the themes, empty: all
    pub language: String,
    /// "landscape" or "portrait", empty: both
    pub orientation: String,
    pub sort: i32,
    pub hide_installed: bool,
}

/// Widths of the sidebars in Library and "Discover" (px) and the collapsed right column.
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

/// Own collection in "Discover" (only on this computer): name and theme identifiers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeList {
    pub name: String,
    pub ids: Vec<String>,
}

/// A location for the weather (from the location search).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherPlace {
    /// Display name, e.g. "Berlin, Germany".
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// State of a running routine.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutineState {
    /// Name of the routine.
    pub name: String,
    /// Per display: what was running before (entry, brightness).
    pub before: std::collections::BTreeMap<String, crate::profiles::ProfileDisplay>,
}

/// Allowed maximum frame rates (images per second to the displays).
pub const FPS_CHOICES: [u32; 6] = [10, 15, 20, 24, 30, 60];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// Closing the window lets the program keep running in the notification area.
    pub close_to_tray: bool,
    /// Last selected display (device identifier or `virtual:<model>`).
    pub selected_display: Option<String>,
    /// Model of the virtual display (old setting, see `virtual_displays`).
    pub virtual_model: String,
    /// Virtual displays (model IDs). `None`: one with `virtual_model`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub virtual_displays: Option<Vec<String>>,
    pub displays: BTreeMap<String, DisplaySettings>,
    /// Color balance as default per model (catalog identifier).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub model_colors: BTreeMap<String, ColorCorrection>,
    /// The setup on first start is done.
    pub setup_done: bool,
    /// The tutorial was shown or skipped.
    pub tutorial_done: bool,
    /// The same for the tutorial of the theme editor.
    pub editor_tutorial_done: bool,
    /// Models for which the question "Does everything look right?" has already been answered.
    pub display_asked: Vec<String>,
    pub appearance: Appearance,
    /// Accent color (index in the app's color selection; 0 = default).
    pub accent: u8,
    /// At most this many images per second to each display (videos, GIFs, animations).
    pub max_fps: u32,
    /// Equalizer in themes without their own setting: 0 soft, 1 direct, 2 hard.
    pub equalizer: u8,
    /// Videos with hardware decoding (Media Foundation with hardware transformations).
    pub video_hardware: bool,
    /// Run the program with high priority.
    pub high_priority: bool,
    /// Volume for sound from themes (0–100).
    pub audio_volume: u8,
    pub audio_muted: bool,
    /// Mute sound while another application plays sound.
    pub audio_mute_others: bool,
    /// Weather: location automatic, entered, or off.
    pub weather_mode: WeatherMode,
    /// Entered location for the weather.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather_place: Option<WeatherPlace>,
    /// Library and "Discover": full view (whole image) instead of tiles.
    pub library_full_view: bool,
    pub discover_full_view: bool,
    /// Tile size (smallest edge in px) in Library and "Discover".
    pub tile_size: u32,
    /// Widths of the sidebars, right column collapsed.
    pub panes: Panes,
    /// `None`: never filtered, then "Discover" shows the display's own size first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discover_filters: Option<DiscoverFilters>,
    /// Check GitHub at startup for a new version.
    pub check_updates: bool,
    /// Random identifier of this installation for the anonymous figures (no account, no name).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stats_id: String,
    /// Currently active routine and what the displays showed before (for resetting, after a program
    /// restart as well).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routine_state: Option<RoutineState>,
    /// Own collections in "Discover".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<ThemeList>,
    /// Version whose "Skip" notice was hidden.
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
            tutorial_done: false,
            editor_tutorial_done: false,
            display_asked: Vec::new(),
            appearance: Appearance::Dark,
            accent: 0,
            max_fps: 30,
            equalizer: 0,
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
            stats_id: String::new(),
            skipped_update: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// Formerly: mounting orientation (0, 90, 180 or 270 degrees). No longer used; the orientation
    /// follows from the content shown. Kept so that old settings remain readable.
    pub rotation: u32,
    /// 0–100 %.
    pub brightness: u8,
    /// Last shown library entry.
    pub last_item: Option<u64>,
    /// Own color balance. `None`: default of the model (if set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorCorrection>,
}

/// Color balance in percent: gain per channel, saturation, gamma and gamma per channel (100 =
/// unchanged).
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
    /// Color warmth: below 100 cooler (less red), above 100 warmer (less blue). 40–160.
    pub warmth: u16,
    /// Hue of red: above 100 mixes a little blue into red areas (against "red looks orange"), below
    /// 100 a little green (against "red looks pink"). 70–130.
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

    /// Bring into allowed ranges (channels 50–150, saturation 0–200, gamma 50–200, gamma per
    /// channel 70–130).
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
        l
    }

    pub fn save(&self, dir: &Path) -> Result<(), StoreError> {
        store::save(&Self::file(dir), self)
    }

    /// At most this many virtual displays.
    pub const MAX_VIRTUAL: usize = 4;

    /// Model IDs of the virtual displays.
    pub fn virtual_list(&self) -> Vec<String> {
        match &self.virtual_displays {
            Some(v) => v.iter().take(Self::MAX_VIRTUAL).cloned().collect(),
            None => vec![self.virtual_model.clone()],
        }
    }

    pub fn display(&self, key: &str) -> DisplaySettings {
        self.displays.get(key).cloned().unwrap_or_default()
    }

    /// Color balance that applies to a display: own one, otherwise the model's.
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
        // Older settings without gamma per channel read as 100.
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
