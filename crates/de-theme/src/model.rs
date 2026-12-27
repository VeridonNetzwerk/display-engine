// SPDX-License-Identifier: GPL-3.0-or-later
//! Aufbau von `theme.json` (Format `detheme`, Version 1).
//!
//! Positionen und Größen sind Anteile der Leinwand (0–1), Schriftgrößen Anteile der
//! Leinwandhöhe. So passt ein Theme auch auf Displays mit anderer Auflösung.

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
    /// Eigene Eigenschaften, die der Nutzer in der Bibliothek einstellen kann
    /// (wie die Benutzereigenschaften in Wallpaper Engine).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<UserProp>,
    /// Ton, der läuft, solange das Theme angezeigt wird (über die Lautsprecher des PCs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<ThemeAudio>,
}

/// Ton eines Themes: Datei in `assets/` (MP3, WAV, M4A, AAC, WMA, FLAC, OGG), läuft in Schleife.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeAudio {
    pub src: String,
    /// Lautstärke dieser Datei, 0–1 (zusätzlich zur Lautstärke in den Einstellungen).
    #[serde(default = "full_volume")]
    pub volume: f32,
}

fn full_volume() -> f32 {
    1.0
}

/// Eine Ebene samt allgemeinen Einstellungen (Name, Sichtbarkeit, Deckkraft, Animation,
/// Verknüpfungen). Verhält sich überall wie die [`Layer`] selbst.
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
    /// Lage und Größe der Ebene (Anteile der Leinwand).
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

/// Bewegung einer Ebene. Eine je Ebene, damit es übersichtlich bleibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anim {
    #[default]
    None,
    /// Deckkraft schwillt an und ab.
    Pulse,
    /// An und aus.
    Blink,
    /// Dreht sich um die Mitte.
    Spin,
    /// Läuft nach links durch (Laufschrift), taucht rechts wieder auf.
    ScrollLeft,
    ScrollRight,
    ScrollUp,
    ScrollDown,
    /// Zittert um `amount` Pixel.
    Shake,
    /// Schwebt sanft auf und ab.
    Float,
    /// Wächst und schrumpft.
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

/// Allgemeine Einstellungen einer Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fx {
    /// Name in der Ebenenliste (leer = Art der Ebene).
    pub name: String,
    pub hidden: bool,
    /// 0–1.
    pub opacity: f32,
    /// Feste Drehung in Grad (im Uhrzeigersinn).
    pub rotate: f32,
    pub anim: Anim,
    /// Sekunden für einen Durchlauf.
    pub period: f32,
    /// Stärke: Pixel bei Bewegung, Anteil bei Pulsieren/Atmen.
    pub amount: f32,
    /// Nur zeigen, wenn diese Ja/Nein-Eigenschaft an ist.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub show_if: String,
    /// Hauptfarbe aus dieser Farb-Eigenschaft.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color_from: String,
    /// Text aus dieser Text-Eigenschaft (nur Textebenen).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text_from: String,
    /// Deckkraft aus dieser Regler-Eigenschaft (Wert zwischen min und max → 0–1).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub opacity_from: String,
    /// Balken und Ringe in so vielen Abschnitten mit Lücken (0 = durchgehend).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub segments: u32,
    /// Balken füllt von rechts bzw. von oben.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Ringe mit geraden statt runden Enden.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub square: bool,
    /// Sensorwert links mit Leerzeichen auf so viele Zeichen auffüllen (0 = nicht), wie
    /// turing-smart-screen es tut („ 42%“).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub pad: u32,
    /// Verlauf: Farbe der Fläche unter der Linie (leer: Linienfarbe, durchscheinend).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fill: String,
    /// Verlauf: Rahmenfarbe (leer: kein Rahmen) und Rahmenbreite als Anteil der Leinwandhöhe.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub border: String,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub border_width: f32,
    /// Verlauf: Linienbreite als Anteil der Leinwandhöhe (0: Standard).
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub line_width: f32,
    /// Zeiger: zusätzliche Drehung aus diesem Sensor. Ein Wert zwischen `rotate_min` und
    /// `rotate_max` dreht um 0 bis `rotate_sweep` Grad (im Uhrzeigersinn) um die Mitte der Ebene.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rotate_from: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub rotate_min: f64,
    #[serde(skip_serializing_if = "is_hundred")]
    pub rotate_max: f64,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub rotate_sweep: f32,
    /// Schlüsselbilder auf der Zeitleiste, nach Zeit sortiert.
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

    /// Braucht laufende Neuzeichnung (Animation).
    pub fn animated(&self) -> bool {
        (self.anim != Anim::None || self.keys.len() > 1) && !self.hidden
    }
}

/// Art einer eigenen Eigenschaft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PropKind {
    Color { value: String },
    Toggle { value: bool },
    Slider { min: f64, max: f64, value: f64 },
    Text { value: String },
}

/// Eigene Eigenschaft: `id` ist der interne Name, `label` steht in der Bibliothek.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProp {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: PropKind,
}

impl UserProp {
    /// Standardwert als Text (so wird er auch in der Bibliothek gespeichert).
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
    /// Display, für das das Theme gemacht ist (Kennung aus dem Katalog, z. B.
    /// `turzx-9.2-usb`). Leer: nur die Größe der Leinwand zählt.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub display: String,
    /// Aus welchem fremden Format das Theme umgewandelt wurde, z. B. `TURZX (.turtheme)`.
    /// Leer: in Display Engine gemacht. Beim Teilen fragt Display Engine dann nach dem
    /// ursprünglichen Urheber.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub origin: String,
    /// Eigene Version („Fork“) eines Themes aus „Entdecken“: welches Theme das Vorbild ist.
    /// Beim Teilen zeigt „Entdecken“ dann „Fork von …“ mit Verweis auf das Original.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork_of: Option<ForkOf>,
}

/// Vorbild eines Forks (siehe [`Meta::fork_of`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ForkOf {
    /// Kennung in „Entdecken“ (leer: Vorbild war nicht geteilt).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Name und Urheber des Vorbilds, wie sie beim Forken bekannt waren.
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Canvas {
    /// Referenzgröße in Pixeln (meist die des Displays, für das das Theme gemacht ist).
    pub width: u32,
    pub height: u32,
    #[serde(default = "black")]
    pub background: String,
    /// Neu zeichnen alle … Millisekunden (Uhr mit Sekunden: 1000).
    #[serde(default = "second")]
    pub refresh_ms: u32,
    /// Länge der Zeitleiste in Sekunden; die Schlüsselbilder laufen in Schleife.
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

/// Rechteck in Leinwandanteilen.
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
    /// Schriftfamilie aus Windows (`Segoe UI`) oder eine Datei im Theme (`assets/x.ttf`).
    #[serde(default = "segoe")]
    pub font: String,
    #[serde(default)]
    pub bold: bool,
    /// Anteil der Leinwandhöhe.
    pub size: f32,
    #[serde(default = "white")]
    pub color: String,
    #[serde(default)]
    pub align: Align,
    /// Wie Windows GDI+ `DrawString` setzen (Themes aus der TURZX-App): Das Rechteck hängt
    /// links/mittig/rechts und oben am GDI+-Zeilenkasten, der Text wird nicht verkleinert.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gdi: bool,
    /// Farbverlauf von `color` nach dieser Farbe (leer = einfarbig), über den Textkasten.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gradient: String,
    /// Richtung des Verlaufs: 0 waagerecht (links → rechts), 1 senkrecht (oben → unten),
    /// 2 diagonal (links oben → rechts unten), 3 diagonal (rechts oben → links unten).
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

/// Wie ein Sensorwert als Text erscheint. Feste Muster, keine freien Format-Strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueFormat {
    /// Wert mit Einheit, passend skaliert (`63 °C`, `2,5 MB/s`).
    #[default]
    ValueUnit,
    /// Nur die Zahl, gerundet.
    Value,
    /// Bytes als ganze Megabyte, ohne Einheit (für Hintergründe mit aufgemalter Einheit).
    Mb,
    /// Bytes als Gigabyte mit einer Nachkommastelle, ohne Einheit.
    Gb,
    /// MHz als GHz mit einer Nachkommastelle, ohne Einheit.
    Ghz,
    /// Bytes/s als ganze KB/s, ohne Einheit.
    KbS,
    /// Bytes/s als MB/s mit einer Nachkommastelle, ohne Einheit.
    MbS,
    /// Zahl mit zwei Nachkommastellen (z. B. Spannung in Volt).
    Value2,
    /// Bytes als ganze Gigabyte, ohne Einheit.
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

    /// Name wie in `theme.json`.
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

    /// Datenrate mit angehängtem „KB/s“: ab 1 MB/s ganze MB/s, wie es die TURZX-App schreibt
    /// („888KB/s“, „1MB/s“). `None`: gilt für diese Ausgabe nicht.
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

    /// Wert als Text. `unit_text` formatiert mit Einheit (nur für `ValueUnit`).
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

/// Feste Uhr- und Datumsmuster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockFormat {
    /// 14:05
    #[default]
    Time,
    /// 14:05:09
    TimeSeconds,
    /// Montag, 29. November
    DateLong,
    /// 29.11.2026 (DE) bzw. 2026-11-29 (EN)
    DateShort,
    /// Montag
    Weekday,
    /// 2026-11-29 (in jeder Sprache)
    DateIso,
    /// Mo (DE) bzw. Mon (EN)
    WeekdayShort,
    /// Mon (immer Englisch, wie „Day_en“ in TURZX-Themes)
    WeekdayShortEn,
    /// 2026
    Year,
    /// 11 (Monat, zweistellig)
    Month,
    /// 29 (Tag, zweistellig)
    Day,
    /// 14 (Stunde, zweistellig)
    Hour,
    /// 05 (Minute, zweistellig)
    Minute,
    /// 02 (Stunde im 12-Stunden-Takt, zweistellig; wie „h_12“ in TURZX-Themes)
    Hour12,
    /// 09 (Sekunde, zweistellig)
    Second,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Layer {
    /// Gefüllte Fläche, wahlweise mit runden Ecken.
    Rect {
        rect: Rect,
        color: String,
        /// Eckenradius als Anteil der Leinwandhöhe.
        #[serde(default)]
        radius: f32,
    },
    /// Bild aus dem Theme (`assets/…`).
    Image {
        rect: Rect,
        src: String,
        /// `true`: füllen und beschneiden, `false`: ganz zeigen.
        #[serde(default)]
        cover: bool,
    },
    /// Video aus dem Theme (`assets/…`, MP4 u. a.), läuft in Schleife. `poster` ist ein Bild,
    /// das gezeigt wird, solange (oder wo) das Video nicht abgespielt werden kann.
    Video {
        rect: Rect,
        src: String,
        #[serde(default)]
        cover: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poster: Option<String>,
        /// Ausschnitt des Videos (Anteile des Videobilds), der gezeigt wird. Gilt nur für das
        /// Video, nicht für `poster` (das ist schon der fertige Ausschnitt).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<Rect>,
        /// Drehung des Videobilds im Uhrzeigersinn (0, 90, 180, 270), nach `crop`. Für Videos,
        /// die hochkant gespeichert sind, aber quer gezeigt werden (und umgekehrt).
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
    /// Kreisbogen um die Mitte von `rect`.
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
        /// Dicke als Anteil der Leinwandhöhe.
        thickness: f32,
        /// Start in Grad (0 = oben, im Uhrzeigersinn) und Umfang in Grad.
        #[serde(default = "start")]
        start: f32,
        #[serde(default = "sweep")]
        sweep: f32,
    },
    /// Verlauf der letzten Werte als Linie mit Fläche.
    Graph {
        rect: Rect,
        sensor: String,
        #[serde(default)]
        min: f64,
        #[serde(default = "hundred")]
        max: f64,
        color: String,
        /// Anzahl Punkte (bei 1 Bild/s = Sekunden).
        #[serde(default = "sixty")]
        points: u32,
    },
    Clock {
        rect: Rect,
        #[serde(default)]
        format: ClockFormat,
        style: TextStyle,
    },
    /// Coverbild des Stücks, das gerade läuft (Spotify, Browser …).
    Cover {
        rect: Rect,
        /// Eckenradius als Anteil der Leinwandhöhe.
        #[serde(default)]
        radius: f32,
    },
    /// Balken, die zu dem ausschlagen, was gerade zu hören ist.
    Visualizer {
        rect: Rect,
        color: String,
        #[serde(default = "bars")]
        bars: u32,
        /// Wie die Balken reagieren: leer = wie in den Einstellungen, sonst `soft`,
        /// `direct` oder `hard`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        response: String,
    },
    /// Fallende Teilchen als fertiger Effekt: Regen, Schnee oder Blätter.
    Particles {
        rect: Rect,
        /// `rain`, `snow` oder `leaves`.
        effect: String,
        color: String,
        #[serde(default = "amount")]
        amount: u32,
        /// Tempo und Größe in Prozent.
        #[serde(default = "percent")]
        speed: u32,
        #[serde(default = "percent")]
        size: u32,
    },
    /// 3D-Objekt, zu einem flachen Bild gezeichnet.
    Model {
        rect: Rect,
        /// `builtin:cube` u. a. oder eine OBJ-/STL-Datei in `assets/`.
        src: String,
        color: String,
        /// Neigung, Drehung um die Hochachse und in der Bildebene, in Grad.
        #[serde(default)]
        rx: f32,
        #[serde(default)]
        ry: f32,
        #[serde(default)]
        rz: f32,
        /// Sekunden für eine Umdrehung um die Hochachse (0 = steht still).
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        spin: f32,
        /// Nur das Kantennetz zeichnen.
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
/// Arten von [`Layer::Particles`].
pub const EFFECTS: [&str; 3] = ["rain", "snow", "leaves"];

/// Auswahl im Editor für die Reaktion des Equalizers; `eq_auto` wird leer gespeichert.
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

/// Farbe aus dem Coverbild des laufenden Stücks (Wert für `Fx::color_from`).
pub const COVER_COLOR: &str = "media.cover";
/// Feste Bedingungen für `Fx::show_if` neben den eigenen Ja/Nein-Eigenschaften.
pub const SHOW_IF_BUILTIN: [&str; 2] = ["media.playing", "mic.muted"];

fn sixty() -> u32 {
    60
}

impl Layer {
    /// Zeigt etwas vom laufenden Stück (Cover oder `{media.…}`).
    pub fn is_media(&self) -> bool {
        match self {
            Layer::Cover { .. } | Layer::Visualizer { .. } => true,
            Layer::Text { text, .. } => text.contains("{media."),
            _ => false,
        }
    }

    /// Sensor, den diese Ebene braucht.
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

/// Farbe aus `#rrggbb` oder `#rrggbbaa`.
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

/// Uhrzeiger: Pseudo-Sensoren für `Fx::rotate_from`, die aus der Uhrzeit kommen. Stunde 0–12,
/// Minute und Sekunde 0–60; Stunde und Minute laufen stufenlos mit.
pub const CLOCK_NEEDLES: [&str; 4] = [
    "clock.hour12",
    "clock.hour24",
    "clock.minute",
    "clock.second",
];

/// Wert eines Uhrzeigers, `None` bei anderen Kennungen.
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
