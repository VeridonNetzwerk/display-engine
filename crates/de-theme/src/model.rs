// SPDX-License-Identifier: GPL-3.0-or-later
//! Structure of `theme.json` (format `detheme`, version 1).
//!
//! Positions and sizes are fractions of the canvas (0–1), font sizes are fractions of the canvas
//! height. This way a theme also fits displays with a different resolution.

use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "detheme";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub format: String,
    pub version: u32,
    pub meta: Meta,
    pub canvas: Canvas,
    #[serde(default)]
    pub layers: Vec<LayerEntry>,
    /// Custom properties that the user can set in the library (like the user properties in
    /// Wallpaper Engine).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<UserProp>,
    /// Sound that plays while the theme is displayed (via the PC's speakers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<ThemeAudio>,
}

/// Sound of a theme: file in `assets/` (MP3, WAV, M4A, AAC, WMA, FLAC, OGG), plays in a loop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeAudio {
    pub src: String,
    /// Volume of this file, 0–1 (in addition to the volume in the settings).
    #[serde(default = "full_volume")]
    pub volume: f32,
}

fn full_volume() -> f32 {
    1.0
}

/// A layer plus general settings (name, visibility, opacity, animation, links). Behaves everywhere
/// like the [`Layer`] itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerEntry {
    #[serde(flatten)]
    pub layer: Layer,
    #[serde(default, skip_serializing_if = "Fx::is_default")]
    pub fx: Fx,
}

impl From<Layer> for LayerEntry {
    fn from(layer: Layer) -> Self {
        Self {
            layer,
            fx: Fx::default(),
        }
    }
}

impl LayerEntry {
    /// Position and size of the layer (fractions of the canvas).
    pub fn layer_rect(&self) -> Rect {
        match &self.layer {
            Layer::Rect { rect, .. }
            | Layer::Image { rect, .. }
            | Layer::Video { rect, .. }
            | Layer::Text { rect, .. }
            | Layer::Sensor { rect, .. }
            | Layer::Bar { rect, .. }
            | Layer::Ring { rect, .. }
            | Layer::Graph { rect, .. }
            | Layer::Clock { rect, .. }
            | Layer::Cover { rect, .. }
            | Layer::Visualizer { rect, .. }
            | Layer::Particles { rect, .. }
            | Layer::Model { rect, .. } => *rect,
        }
    }
}

impl std::ops::Deref for LayerEntry {
    type Target = Layer;
    fn deref(&self) -> &Layer {
        &self.layer
    }
}

impl std::ops::DerefMut for LayerEntry {
    fn deref_mut(&mut self) -> &mut Layer {
        &mut self.layer
    }
}

/// Movement of a layer. One per layer, so it stays clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anim {
    #[default]
    None,
    /// Opacity swells up and down.
    Pulse,
    /// On and off.
    Blink,
    /// Rotates around the center.
    Spin,
    /// Runs through to the left (marquee), reappears on the right.
    ScrollLeft,
    ScrollRight,
    ScrollUp,
    ScrollDown,
    /// Trembles by `amount` pixels.
    Shake,
    /// Floats gently up and down.
    Float,
    /// Grows and shrinks.
    Breathe,
}

impl Anim {
    pub const ALL: [Anim; 11] = [
        Anim::None,
        Anim::Pulse,
        Anim::Blink,
        Anim::Spin,
        Anim::ScrollLeft,
        Anim::ScrollRight,
        Anim::ScrollUp,
        Anim::ScrollDown,
        Anim::Shake,
        Anim::Float,
        Anim::Breathe,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Anim::None => "none",
            Anim::Pulse => "pulse",
            Anim::Blink => "blink",
            Anim::Spin => "spin",
            Anim::ScrollLeft => "scroll_left",
            Anim::ScrollRight => "scroll_right",
            Anim::ScrollUp => "scroll_up",
            Anim::ScrollDown => "scroll_down",
            Anim::Shake => "shake",
            Anim::Float => "float",
            Anim::Breathe => "breathe",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == k)
    }
}

/// General settings of a layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fx {
    /// Name in the layer list (empty = type of the layer).
    pub name: String,
    pub hidden: bool,
    /// 0–1.
    pub opacity: f32,
    /// Fixed rotation in degrees (clockwise).
    pub rotate: f32,
    pub anim: Anim,
    /// Seconds for one pass.
    pub period: f32,
    /// Strength: pixels for movement, fraction for pulsing/breathing.
    pub amount: f32,
    /// Only show when this yes/no property is on.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub show_if: String,
    /// Main color from this color property.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color_from: String,
    /// Text from this text property (text layers only).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text_from: String,
    /// Opacity from this slider property (value between min and max → 0–1).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub opacity_from: String,
    /// Bars and rings in this many segments with gaps (0 = continuous).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub segments: u32,
    /// Bar fills from the right or from the top.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Rings with straight instead of round ends.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub square: bool,
    /// Sensor value on the left, padded with spaces to this many characters (0 = none), as
    /// turing-smart-screen does it (" 42%").
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub pad: u32,
    /// Gradient: color of the area under the line (empty: line color, translucent).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fill: String,
    /// Gradient: border color (empty: no border) and border width as a fraction of the canvas
    /// height.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub border: String,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub border_width: f32,
    /// Gradient: line width as a fraction of the canvas height (0: default).
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub line_width: f32,
    /// Pointer: additional rotation from this sensor. A value between `rotate_min` and
    /// `rotate_max` rotates by 0 to `rotate_sweep` degrees (clockwise) around the center of the layer.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rotate_from: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub rotate_min: f64,
    #[serde(skip_serializing_if = "is_hundred")]
    pub rotate_max: f64,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub rotate_sweep: f32,
    /// Keyframes on the timeline, sorted by time.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<crate::anim::Key>,
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn is_hundred(v: &f64) -> bool {
    *v == 100.0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

impl Default for Fx {
    fn default() -> Self {
        Self {
            name: String::new(),
            hidden: false,
            opacity: 1.0,
            rotate: 0.0,
            anim: Anim::None,
            period: 2.0,
            amount: 0.5,
            show_if: String::new(),
            color_from: String::new(),
            text_from: String::new(),
            opacity_from: String::new(),
            segments: 0,
            reverse: false,
            square: false,
            pad: 0,
            fill: String::new(),
            border: String::new(),
            border_width: 0.0,
            rotate_from: String::new(),
            rotate_min: 0.0,
            rotate_max: 100.0,
            rotate_sweep: 0.0,
            line_width: 0.0,
            keys: Vec::new(),
        }
    }
}

impl Fx {
    pub fn is_default(&self) -> bool {
        *self == Fx::default()
    }

    /// Requires continuous redrawing (animation).
    pub fn animated(&self) -> bool {
        (self.anim != Anim::None || self.keys.len() > 1) && !self.hidden
    }
}

/// Type of a custom property.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PropKind {
    Color { value: String },
    Toggle { value: bool },
    Slider { min: f64, max: f64, value: f64 },
    Text { value: String },
}

/// Custom property: `id` is the internal name, `label` is shown in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProp {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: PropKind,
}

impl UserProp {
    /// Default value as text (this is how it is stored in the library too).
    pub fn default_text(&self) -> String {
        match &self.kind {
            PropKind::Color { value } | PropKind::Text { value } => value.clone(),
            PropKind::Toggle { value } => value.to_string(),
            PropKind::Slider { value, .. } => value.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Meta {
    pub name: String,
    pub author: String,
    /// SPDX-Kennung, z. B. `CC-BY-4.0`.
    pub license: String,
    pub tags: Vec<String>,
    /// Display the theme is made for (identifier from the catalog, e.g.
    /// `turzx-9.2-usb`). Empty: only the canvas size counts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub display: String,
    /// Which foreign format the theme was converted from, e.g. `TURZX (.turtheme)`. Empty: made in
    /// Display Engine. When sharing, Display Engine then asks for the original author.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub origin: String,
    /// Own version ("fork") of a theme from "Discover": which theme is the source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork_of: Option<ForkOf>,
}

/// Source of a fork (see [`Meta::fork_of`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ForkOf {
    /// Identifier in "Discover" (empty: source was not shared).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Name and author of the source, as known when forking.
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Canvas {
    /// Reference size in pixels (usually that of the display the theme is made for).
    pub width: u32,
    pub height: u32,
    #[serde(default = "black")]
    pub background: String,
    /// Redraw all … milliseconds (clock with seconds: 1000).
    #[serde(default = "second")]
    pub refresh_ms: u32,
    /// Length of the timeline in seconds; the keyframes loop.
    #[serde(default = "four", skip_serializing_if = "is_four")]
    pub duration: f32,
}

fn four() -> f32 {
    4.0
}
fn is_four(v: &f32) -> bool {
    *v == 4.0
}
fn black() -> String {
    "#000000".into()
}
fn second() -> u32 {
    1000
}

/// Rectangle in canvas proportions.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextStyle {
    /// Font family from Windows (`Segoe UI`) or a file in the theme (`assets/x.ttf`).
    #[serde(default = "segoe")]
    pub font: String,
    #[serde(default)]
    pub bold: bool,
    /// Share of the canvas height.
    pub size: f32,
    #[serde(default = "white")]
    pub color: String,
    #[serde(default)]
    pub align: Align,
    /// How Windows GDI+ `DrawString` works (themes from the TURZX app): the rectangle is anchored
    /// left/center/right and at the top of the GDI+ line box, the text is not scaled down.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gdi: bool,
    /// Color gradient from `color` to this color (empty = solid color), over the text box.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gradient: String,
    /// Direction of the gradient: 0 horizontal (left → right), 1 vertical (top → bottom), 2
    /// diagonal (top left → bottom right), 3 diagonal (top right → bottom left).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub gradient_dir: u8,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn segoe() -> String {
    "Segoe UI".into()
}
fn white() -> String {
    "#ffffff".into()
}

/// How a sensor value appears as text. Fixed patterns, no free format strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueFormat {
    /// Value with unit, scaled appropriately (`63 °C`, `2.5 MB/s`).
    #[default]
    ValueUnit,
    /// Just the number, rounded.
    Value,
    /// Bytes as whole megabytes, without unit (for backgrounds with a painted-in unit).
    Mb,
    /// Bytes as gigabytes with one decimal place, without unit.
    Gb,
    /// MHz as GHz with one decimal place, without unit.
    Ghz,
    /// Bytes/s as whole KB/s, without unit.
    KbS,
    /// Bytes/s as MB/s with one decimal place, without unit.
    MbS,
    /// Number with two decimal places (e.g. voltage in volts).
    Value2,
    /// Bytes as whole gigabytes, without unit.
    Gb0,
}

impl ValueFormat {
    pub const ALL: [ValueFormat; 9] = [
        ValueFormat::ValueUnit,
        ValueFormat::Value,
        ValueFormat::Mb,
        ValueFormat::Gb,
        ValueFormat::Ghz,
        ValueFormat::KbS,
        ValueFormat::MbS,
        ValueFormat::Value2,
        ValueFormat::Gb0,
    ];

    /// Name as in `theme.json`.
    pub fn key(self) -> &'static str {
        match self {
            ValueFormat::ValueUnit => "value_unit",
            ValueFormat::Value => "value",
            ValueFormat::Mb => "mb",
            ValueFormat::Gb => "gb",
            ValueFormat::Ghz => "ghz",
            ValueFormat::KbS => "kb_s",
            ValueFormat::MbS => "mb_s",
            ValueFormat::Value2 => "value_2",
            ValueFormat::Gb0 => "gb0",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == k)
    }

    /// Data rate with appended "KB/s": from 1 MB/s whole MB/s, as the TURZX app writes it
    /// ("888KB/s", "1MB/s"). `None`: does not apply to this output.
    pub fn rate(self, v: f64, suffix: &str) -> Option<(String, String)> {
        const MB: f64 = 1024.0 * 1024.0;
        let rest = suffix.trim_start().strip_prefix("KB/s")?;
        if self != ValueFormat::KbS || !v.is_finite() || v < MB {
            return None;
        }
        let gap = &suffix[..suffix.len() - suffix.trim_start().len()];
        Some((
            format!("{}", (v / MB).round() as i64),
            format!("{gap}MB/s{rest}"),
        ))
    }

    /// Value as text. `unit_text` formats with unit (only for `ValueUnit`).
    pub fn apply(self, v: f64, de: bool, unit_text: impl FnOnce() -> String) -> String {
        let num = |v: f64, digits: usize| {
            let s = format!("{v:.digits$}");
            if de { s.replace('.', ",") } else { s }
        };
        const MB: f64 = 1024.0 * 1024.0;
        match self {
            ValueFormat::ValueUnit => unit_text(),
            ValueFormat::Value => format!("{}", v.round() as i64),
            ValueFormat::Mb => num(v / MB, 0),
            ValueFormat::Gb => num(v / (MB * 1024.0), 1),
            ValueFormat::Ghz => num(v / 1000.0, 1),
            ValueFormat::KbS => num(v / 1024.0, 0),
            ValueFormat::MbS => num(v / MB, 1),
            ValueFormat::Value2 => num(v, 2),
            ValueFormat::Gb0 => num(v / (MB * 1024.0), 0),
        }
    }
}

/// Fixed clock and date patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockFormat {
    /// 14:05
    #[default]
    Time,
    /// 14:05:09
    TimeSeconds,
    /// Monday, November 29
    DateLong,
    /// 29.11.2026 (DE) or 2026-11-29 (EN)
    DateShort,
    /// Monday
    Weekday,
    /// 2026-11-29 (in every language)
    DateIso,
    /// Mo (DE) or Mon (EN)
    WeekdayShort,
    /// Mon (always English, like "Day_en" in TURZX themes)
    WeekdayShortEn,
    /// 2026
    Year,
    /// 11 (month, two digits)
    Month,
    /// 29 (day, two digits)
    Day,
    /// 14 (hour, two digits)
    Hour,
    /// 05 (minute, two digits)
    Minute,
    /// 02 (hour in 12-hour format, two digits; like "h_12" in TURZX themes)
    Hour12,
    /// 09 (second, two digits)
    Second,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Layer {
    /// Filled area, optionally with rounded corners.
    Rect {
        rect: Rect,
        color: String,
        /// Corner radius as a fraction of the canvas height.
        #[serde(default)]
        radius: f32,
    },
    /// Image from the theme (`assets/…`).
    Image {
        rect: Rect,
        src: String,
        /// `true`: fill and crop, `false`: show in full.
        #[serde(default)]
        cover: bool,
    },
    /// Video from the theme (`assets/…`, MP4 etc.), played in a loop. `poster` is an image shown
    /// while (or wherever) the video cannot be played.
    Video {
        rect: Rect,
        src: String,
        #[serde(default)]
        cover: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poster: Option<String>,
        /// Crop of the video (fractions of the video image) that is shown. Applies only to the
        /// video, not to `poster` (that is already the finished crop).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<Rect>,
        /// Rotation of the video image clockwise (0, 90, 180, 270), after `crop`. For videos stored
        /// in portrait but shown in landscape (and vice versa).
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        rotate: u16,
    },
    Text {
        rect: Rect,
        text: String,
        style: TextStyle,
    },
    Sensor {
        rect: Rect,
        sensor: String,
        #[serde(default)]
        format: ValueFormat,
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        suffix: String,
        style: TextStyle,
    },
    Bar {
        rect: Rect,
        sensor: String,
        #[serde(default)]
        min: f64,
        #[serde(default = "hundred")]
        max: f64,
        color: String,
        #[serde(default = "track")]
        background: String,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        vertical: bool,
    },
    /// Arc around the center of `rect`.
    Ring {
        rect: Rect,
        sensor: String,
        #[serde(default)]
        min: f64,
        #[serde(default = "hundred")]
        max: f64,
        color: String,
        #[serde(default = "track")]
        background: String,
        /// Thickness as a fraction of the canvas height.
        thickness: f32,
        /// Start in degrees (0 = top, clockwise) and extent in degrees.
        #[serde(default = "start")]
        start: f32,
        #[serde(default = "sweep")]
        sweep: f32,
    },
    /// Trend of the last values as a line with area.
    Graph {
        rect: Rect,
        sensor: String,
        #[serde(default)]
        min: f64,
        #[serde(default = "hundred")]
        max: f64,
        color: String,
        /// Number of points (at 1 image/s = seconds).
        #[serde(default = "sixty")]
        points: u32,
    },
    Clock {
        rect: Rect,
        #[serde(default)]
        format: ClockFormat,
        style: TextStyle,
    },
    /// Cover image of the track currently playing (Spotify, browser …).
    Cover {
        rect: Rect,
        /// Corner radius as a fraction of the canvas height.
        #[serde(default)]
        radius: f32,
    },
    /// Bars that react to what is currently being listened to.
    Visualizer {
        rect: Rect,
        color: String,
        #[serde(default = "bars")]
        bars: u32,
        /// How the bars react: empty = as in the settings, otherwise `soft`,
        /// `direct` or `hard`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        response: String,
    },
    /// Falling particles as a finished effect: rain, snow or leaves.
    Particles {
        rect: Rect,
        /// `rain`, `snow` or `leaves`.
        effect: String,
        color: String,
        #[serde(default = "amount")]
        amount: u32,
        /// Speed and size in percent.
        #[serde(default = "percent")]
        speed: u32,
        #[serde(default = "percent")]
        size: u32,
    },
    /// 3D object, drawn to a flat image.
    Model {
        rect: Rect,
        /// `builtin:cube` etc. or an OBJ/STL file in `assets/`.
        src: String,
        color: String,
        /// Tilt, rotation about the vertical axis and in the image plane, in degrees.
        #[serde(default)]
        rx: f32,
        #[serde(default)]
        ry: f32,
        #[serde(default)]
        rz: f32,
        /// Seconds for one revolution about the vertical axis (0 = stands still).
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        spin: f32,
        /// Draw only the edge network.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wire: bool,
    },
}

fn hundred() -> f64 {
    100.0
}
fn track() -> String {
    "#ffffff22".into()
}
fn start() -> f32 {
    -135.0
}
fn sweep() -> f32 {
    270.0
}
/// Types of [`Layer::Particles`].
pub const EFFECTS: [&str; 3] = ["rain", "snow", "leaves"];

/// Selection in the editor for the equalizer's reaction; `eq_auto` is stored as empty.
pub const RESPONSES: [&str; 4] = ["eq_auto", "eq_soft", "eq_direct", "eq_hard"];

fn amount() -> u32 {
    60
}
fn percent() -> u32 {
    100
}
fn bars() -> u32 {
    24
}

/// Color from the cover image of the currently playing track (value for `Fx::color_from`).
pub const COVER_COLOR: &str = "media.cover";
/// Fixed conditions for `Fx::show_if` in addition to its own yes/no properties.
pub const SHOW_IF_BUILTIN: [&str; 2] = ["media.playing", "mic.muted"];

fn sixty() -> u32 {
    60
}

impl Layer {
    /// Shows something from the currently playing track (cover or `{media.…}`).
    pub fn is_media(&self) -> bool {
        match self {
            Layer::Cover { .. } | Layer::Visualizer { .. } => true,
            Layer::Text { text, .. } => text.contains("{media."),
            _ => false,
        }
    }

    /// Sensor that this layer needs.
    pub fn sensor(&self) -> Option<&str> {
        match self {
            Layer::Sensor { sensor, .. }
            | Layer::Bar { sensor, .. }
            | Layer::Ring { sensor, .. }
            | Layer::Graph { sensor, .. } => Some(sensor),
            _ => None,
        }
    }
}

/// Color from `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(s: &str) -> Option<[u8; 4]> {
    let h = s.strip_prefix('#')?;
    if !h.is_ascii() {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some([b(0)?, b(2)?, b(4)?, 255]),
        8 => Some([b(0)?, b(2)?, b(4)?, b(6)?]),
        _ => None,
    }
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

/// Clock hands: pseudo-sensors for `Fx::rotate_from` derived from the time of day. Hour 0–12,
/// minute and second 0–60; hour and minute move continuously.
pub const CLOCK_NEEDLES: [&str; 4] = [
    "clock.hour12",
    "clock.hour24",
    "clock.minute",
    "clock.second",
];

/// Value of a clock hand, `None` for other identifiers.
pub fn clock_needle(id: &str, t: &crate::clock::LocalTime) -> Option<f64> {
    let s = t.second as f64;
    let m = t.minute as f64 + s / 60.0;
    let h = t.hour as f64 + m / 60.0;
    match id {
        "clock.hour12" => Some(h % 12.0),
        "clock.hour24" => Some(h),
        "clock.minute" => Some(m),
        "clock.second" => Some(s),
        _ => None,
    }
}
