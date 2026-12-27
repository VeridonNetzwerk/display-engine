// SPDX-License-Identifier: GPL-3.0-or-later
//! Einstellungen: Aussehen, Leistung, Priorität, Audio, Über.

use super::*;
use crate::{Pal, St};
use de_core::settings::{Appearance, FPS_CHOICES};

/// Ist in Windows „Hell“ für Apps eingestellt?
#[cfg(windows)]
pub fn windows_light() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut v = 0u32;
    let mut len = 4u32;
    // SAFETY: Ausgabepuffer passt zu einem DWORD.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut len),
        )
    };
    r.is_ok() && v == 1
}

#[cfg(not(windows))]
pub fn windows_light() -> bool {
    false
}

/// Eigene Prozesspriorität setzen (nur dieses Programm).
#[cfg(windows)]
pub fn set_priority(high: bool) {
    use windows::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass,
    };
    // „Hoch“ heißt hier „höher als normal“: genug für flüssige Videos, ohne Windows auszubremsen.
    let class = if high {
        ABOVE_NORMAL_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    // SAFETY: Pseudo-Handle des eigenen Prozesses.
    let _ = unsafe { SetPriorityClass(GetCurrentProcess(), class) };
}

#[cfg(not(windows))]
pub fn set_priority(_high: bool) {}

/// Wählbare Akzentfarben für Auswahl und Hervorhebung. Hauptknöpfe sind immer schwarz
/// (tags) bzw. hell (nachts); der Akzent färbt Auswahlrahmen, Reiter und Markierungen.
pub(super) const ACCENTS: [u32; 8] = [
    0,        // Logo (Standard): Weiß bei Nacht, Nachtblau bei Tag
    0x7c3aed, // Violett
    0x2563eb, // Blau
    0x0e8a9a, // Petrol
    0x16a34a, // Grün
    0x5865f2, // Indigo
    0xdb2777, // Pink
    0xdc2626, // Rot
];

fn accent_color(i: u8) -> slint::Color {
    let c = ACCENTS[(i as usize).min(ACCENTS.len() - 1)];
    let alpha = if c == 0 { 0 } else { 255 };
    slint::Color::from_argb_u8(alpha, (c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn appearance_index(a: Appearance) -> i32 {
    match a {
        Appearance::Dark => 0,
        Appearance::Light => 1,
        Appearance::System => 2,
    }
}

impl App {
    /// Einstellungen beim Start anwenden (Engine, Priorität, Video) und in die Oberfläche geben.
    pub fn apply_prefs(&mut self) {
        let s = &self.settings;
        de_media::video::set_hardware(s.video_hardware);
        set_priority(s.high_priority);
        let _ = self.engine.send(Cmd::MaxFps(s.max_fps));
        de_theme::render::set_eq_style(s.equalizer);
        self.apply_audio();
        self.start_weather();
        self.push_prefs();
        self.push_sensors();
    }

    pub(super) fn apply_audio(&self) {
        let s = &self.settings;
        de_media::audio::set_volume(s.audio_volume, s.audio_muted, s.audio_mute_others);
    }

    pub(super) fn push_prefs(&self) {
        let Some(w) = &self.window else { return };
        let s = &self.settings;
        let light = match s.appearance {
            Appearance::Dark => false,
            Appearance::Light => true,
            Appearance::System => windows_light(),
        };
        w.global::<Pal>().set_light(light);
        w.global::<Pal>().set_accent_pick(accent_color(s.accent));
        let g = w.global::<St>();
        g.set_appearance(appearance_index(s.appearance));
        let accents: Vec<slint::Color> = (0..ACCENTS.len() as u8).map(accent_color).collect();
        g.set_accents(ModelRc::new(VecModel::from(accents)));
        g.set_accent((s.accent as usize).min(ACCENTS.len() - 1) as i32);
        let opts: Vec<SharedString> = FPS_CHOICES
            .iter()
            .map(|f| tf("set.fps.n", &[("0", &f.to_string())]).into())
            .collect();
        g.set_fps_options(ModelRc::new(VecModel::from(opts)));
        let idx = FPS_CHOICES
            .iter()
            .position(|f| *f >= s.max_fps)
            .unwrap_or(FPS_CHOICES.len() - 1);
        g.set_fps_index(idx as i32);
        g.set_video_hw(s.video_hardware as i32);
        g.set_high_priority(s.high_priority);
        g.set_equalizer(i32::from(s.equalizer.min(2)));
        g.set_volume(s.audio_volume as f32);
        g.set_muted(s.audio_muted);
        g.set_mute_others(s.audio_mute_others);
        g.set_data_folder(
            self.dir
                .as_ref()
                .map(|d| d.display().to_string())
                .unwrap_or_default()
                .into(),
        );
    }

    fn appearance_changed(&mut self, i: i32) {
        self.settings.appearance = match i {
            1 => Appearance::Light,
            2 => Appearance::System,
            _ => Appearance::Dark,
        };
        self.schedule_save();
        self.push_prefs();
    }

    fn accent_changed(&mut self, i: i32) {
        self.settings.accent = i.clamp(0, ACCENTS.len() as i32 - 1) as u8;
        self.schedule_save();
        self.push_prefs();
    }

    fn fps_changed(&mut self, i: i32) {
        let f = FPS_CHOICES.get(i.max(0) as usize).copied().unwrap_or(30);
        self.settings.max_fps = f;
        self.schedule_save();
        let _ = self.engine.send(Cmd::MaxFps(f));
    }

    fn equalizer_changed(&mut self, i: i32) {
        self.settings.equalizer = i.clamp(0, 2) as u8;
        de_theme::render::set_eq_style(self.settings.equalizer);
        self.schedule_save();
    }

    fn video_hw_changed(&mut self, i: i32) {
        self.settings.video_hardware = i == 1;
        de_media::video::set_hardware(i == 1);
        self.schedule_save();
        self.show_toast(t("set.video_fw_applied"));
    }

    fn priority_changed(&mut self, v: bool) {
        self.settings.high_priority = v;
        set_priority(v);
        self.schedule_save();
    }

    fn audio_changed(&mut self) {
        let Some(w) = &self.window else { return };
        let g = w.global::<St>();
        self.settings.audio_volume = g.get_volume().round().clamp(0.0, 100.0) as u8;
        self.settings.audio_muted = g.get_muted();
        self.settings.audio_mute_others = g.get_mute_others();
        self.schedule_save();
        self.apply_audio();
    }

    fn open_crash_log(&mut self) {
        match self.dir.as_deref().map(crate::crash::file) {
            Some(p) if p.exists() => help::open_external(&p.to_string_lossy()),
            _ => self.show_toast(t("set.about.no_crash")),
        }
    }

    fn open_about_url(&self, what: &str) {
        let base = help::ISSUE_REPO.unwrap_or("https://github.com/VeridonNetzwerk/display-engine");
        let url = match what {
            "issues" => format!("{base}/issues"),
            "license" => format!("{base}/blob/main/LICENSE"),
            "pawnio" => "https://pawnio.eu/".to_string(),
            "open-meteo" => "https://open-meteo.com/".to_string(),
            _ => base.to_string(),
        };
        help::open_external(&url);
    }
}

pub fn wire(w: &AppWindow) {
    let g = w.global::<St>();
    g.on_accent_changed(|i| {
        with_app(|a| a.accent_changed(i));
    });
    g.on_intro_again(|| {
        with_app(|a| {
            if let Some(w) = &a.window {
                w.set_settings_open(false);
                w.set_setup_step(0);
                w.set_setup_open(true);
            }
        });
    });
    g.on_appearance_changed(|i| {
        with_app(|a| a.appearance_changed(i));
    });
    g.on_fps_changed(|i| {
        with_app(|a| a.fps_changed(i));
    });
    g.on_equalizer_changed(|i| {
        with_app(|a| a.equalizer_changed(i));
    });
    g.on_video_hw_changed(|i| {
        with_app(|a| a.video_hw_changed(i));
    });
    g.on_high_priority_changed(|v| {
        with_app(|a| a.priority_changed(v));
    });
    g.on_audio_changed(|| {
        with_app(|a| a.audio_changed());
    });
    g.on_open_url(|what| {
        with_app(|a| a.open_about_url(what.as_str()));
    });
    g.on_open_crash_log(|| {
        with_app(|a| a.open_crash_log());
    });
    g.on_open_data_folder(|| {
        with_app(|a| {
            if let Some(d) = &a.dir {
                help::open_external(&d.display().to_string());
            }
        });
    });
}
