// SPDX-License-Identifier: GPL-3.0-or-later
//! Zeichnet ein Theme mit aktuellen Sensorwerten in ein Bild in Leinwandgröße.

use crate::clock::{self, LocalTime};
use crate::font::FontBook;
use crate::model::{Align, Anim, Fx, Layer, LayerEntry, PropKind, Rect, TextStyle, parse_color};
use crate::package::Package;
use ab_glyph::{Font as _, FontVec, GlyphId, PxScale, ScaleFont as _};
use de_sensors::Readings;
use de_sensors::media::NowPlaying;
use image::RgbaImage;
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform,
};

/// Größte Bildseite für Bilder im Theme (nach dem Dekodieren).
const MAX_IMAGE_SIDE: u32 = 4096;

pub struct Renderer {
    pkg: Package,
    fonts: FontBook,
    /// (Datei, Breite, Höhe, füllen) → fertig skaliertes Bild. So bleibt der Zwischenspeicher
    /// gültig, wenn der Editor Ebenen umsortiert.
    images: HashMap<(String, u32, u32, bool), Option<Pixmap>>,
    /// Aktuelles Bild je Video-Ebene (von außen geliefert, z. B. vom Videodecoder).
    video_frames: HashMap<usize, image::RgbaImage>,
    /// Fertig eingepasstes Videobild je Ebene, bis ein neues Bild kommt oder sich Größe,
    /// Ausschnitt oder Drehung ändern. Spart das Skalieren bei jedem Neuzeichnen.
    video_scaled: HashMap<usize, (VideoKey, Option<Pixmap>)>,
    /// Graph-Ebene → letzte Werte.
    history: HashMap<usize, VecDeque<f64>>,
    /// Zeichnen in einem Vielfachen der Leinwandgröße (Editor: schärfer auf großen Bildschirmen).
    scale: f32,
    /// Ebene, die gerade gezeichnet wird.
    cur_layer: usize,
    /// Wo der Text einer Ebene beim letzten Zeichnen tatsächlich lag (Anteile der Leinwand).
    text_boxes: HashMap<usize, Rect>,
    de: bool,
    /// Beim Zeichnen einen neuen Verlaufswert aufnehmen (nicht beim Neuzeichnen im Editor).
    advance: bool,
    /// Sekunden seit Start, für Animationen.
    anim_t: f64,
    /// Vom Nutzer gesetzte Werte eigener Eigenschaften (`id` → Text).
    props: HashMap<String, String>,
    /// Fertig gerasterter Text je Ebene. Text ändert sich meist nur im Sensortakt, gezeichnet
    /// wird bei Animationen aber 30-mal pro Sekunde; das Rastern ist der teuerste Teil.
    stamps: HashMap<usize, Stamp>,
    sprites: HashMap<usize, Sprite>,
    /// Weicher Equalizer: Zeit und Pegel des letzten Bildes je Ebene.
    eq: HashMap<usize, (std::time::Instant, [f32; de_sensors::spectrum::BANDS])>,
    /// Feste Musik-Angaben statt der echten (Vorschaubilder: nie das eigene Lied zeigen).
    media: Option<NowPlaying>,
    /// Zuletzt zugeschnittenes Cover je Ebene.
    covers: HashMap<usize, (CoverKey, Option<Pixmap>)>,
    /// Auch Ebenen zeigen, deren feste Bedingung gerade nicht gilt (Editor).
    show_all: bool,
    /// Hauptfarbe des Covers: (Bild, Farbe).
    accent: (usize, Option<[u8; 3]>),
    /// Geladene 3D-Objekte je Datei bzw. Form.
    meshes: HashMap<String, Option<crate::mesh::Mesh>>,
    /// Fertiges Bild je 3D-Ebene, bis sich Ansicht, Größe oder Farbe ändern.
    models: HashMap<usize, (ModelKey, Option<Pixmap>)>,
    /// Neigung und Drehung aus den Schlüsselbildern der Ebene, die gerade gezeichnet wird.
    key_angles: (f32, f32),
}

/// (Datei, Breite, Höhe, Farbe, Netz, Winkel in Zehntelgrad)
type ModelKey = (String, u32, u32, [u8; 4], bool, [i32; 3]);

/// (Bild, Breite, Höhe, Radius)
type CoverKey = (usize, u32, u32, u32);

/// Gerasterter Text einer Ebene: nur der Bereich mit Schrift, vormultipliziert.
struct Stamp {
    key: StampKey,
    x: i32,
    y: i32,
    img: Option<Pixmap>,
    /// Textkasten wie beim Rastern gemessen.
    text_box: Option<Rect>,
}

#[derive(PartialEq)]
struct StampKey {
    text: String,
    style: TextStyle,
    rect: [u32; 4],
    size: (u32, u32),
}

/// Ausschnitt einer gedrehten oder bewegten Bild-Ebene. Er ändert sich nie, nur seine Lage;
/// ohne ihn kostet jedes kleine Bildchen je Bild so viel wie die ganze Fläche.
struct Sprite {
    key: (String, bool, [u32; 4], (u32, u32)),
    area: tiny_skia::IntRect,
    part: Pixmap,
}

/// Rechteck um alles Sichtbare, mit zwei Pixeln Rand für die weiche Kante beim Drehen.
/// `None`: nichts gemalt.
fn painted(pm: &Pixmap) -> Option<tiny_skia::IntRect> {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
    for (y, row) in pm.data().chunks_exact(w * 4).enumerate() {
        // Farben sind vormultipliziert: unsichtbar heißt vier Nullen. Leere Zeilen schnell
        // überspringen.
        let (blocks, rest) = row.as_chunks::<64>();
        if blocks.iter().all(|b| *b == [0; 64]) && rest.iter().all(|b| *b == 0) {
            continue;
        }
        let pixels = row.as_chunks::<4>().0;
        let first = pixels.iter().position(|p| p[3] != 0);
        let last = pixels.iter().rposition(|p| p[3] != 0);
        if let (Some(a), Some(b)) = (first, last) {
            x0 = x0.min(a);
            x1 = x1.max(b + 1);
            y0 = y0.min(y);
            y1 = y + 1;
        }
    }
    if x1 == 0 {
        return None;
    }
    const EDGE: usize = 2;
    let (x0, y0) = (x0.saturating_sub(EDGE), y0.saturating_sub(EDGE));
    let (x1, y1) = ((x1 + EDGE).min(w), (y1 + EDGE).min(h));
    tiny_skia::IntRect::from_xywh(x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// Takt bei animierten Themes (30 Bilder/s).
pub const ANIM_MS: u32 = 16;

/// Wie ein Equalizer auf den Ton reagiert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqStyle {
    /// Gleitet weich nach oben und unten (Standard).
    Soft,
    /// Springt sofort hoch, fällt kurz nach.
    Direct,
    /// Genau das, was gerade klingt, ohne Nachlauf.
    Hard,
}

/// Einstellung des Nutzers für Themes ohne eigene Vorgabe (0 weich, 1 direkt, 2 hart).
static EQ_STYLE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_eq_style(style: u8) {
    EQ_STYLE.store(style, std::sync::atomic::Ordering::Relaxed);
}

fn eq_style(response: &str) -> EqStyle {
    match response {
        "soft" => EqStyle::Soft,
        "direct" => EqStyle::Direct,
        "hard" => EqStyle::Hard,
        _ => match EQ_STYLE.load(std::sync::atomic::Ordering::Relaxed) {
            1 => EqStyle::Direct,
            2 => EqStyle::Hard,
            _ => EqStyle::Soft,
        },
    }
}

/// Pegel weich nachführen (`dt` Sekunden seit dem letzten Bild): hoch zügig, runter träge.
/// Nachbarbänder gleichen sich leicht an, damit die Balken eine ruhige Welle bilden.
fn smooth(shown: &mut [f32], raw: &[f32], dt: f32) {
    const RISE: f32 = 0.07;
    const FALL: f32 = 0.28;
    let dt = dt.clamp(0.0, 0.25);
    let n = raw.len();
    for i in 0..n.min(shown.len()) {
        let left = raw[i.saturating_sub(1)];
        let right = raw[(i + 1).min(n - 1)];
        let target = 0.25 * left + 0.5 * raw[i] + 0.25 * right;
        let tau = if target > shown[i] { RISE } else { FALL };
        shown[i] += (target - shown[i]) * (1.0 - (-dt / tau).exp());
    }
}

impl Renderer {
    pub fn new(pkg: Package, german: bool) -> Self {
        Self {
            pkg,
            fonts: FontBook::default(),
            images: HashMap::new(),
            video_frames: HashMap::new(),
            video_scaled: HashMap::new(),
            history: HashMap::new(),
            scale: 1.0,
            cur_layer: 0,
            text_boxes: HashMap::new(),
            de: german,
            advance: true,
            anim_t: 0.0,
            props: HashMap::new(),
            stamps: HashMap::new(),
            sprites: HashMap::new(),
            eq: HashMap::new(),
            media: None,
            covers: HashMap::new(),
            show_all: false,
            accent: (0, None),
            meshes: HashMap::new(),
            models: HashMap::new(),
            key_angles: (0.0, 0.0),
        }
    }

    /// Feste Musik-Angaben verwenden; `None`: was wirklich läuft.
    pub fn set_media(&mut self, media: Option<NowPlaying>) {
        self.media = media;
    }

    /// Für den Editor: Ebenen mit „nur wenn Musik läuft“ usw. immer zeigen.
    pub fn set_show_all(&mut self, on: bool) {
        self.show_all = on;
    }

    /// Feste Bedingung für `show_if`; bei Beispielwerten und im Editor immer erfüllt.
    fn condition(&self, id: &str) -> bool {
        if self.show_all || self.media.is_some() {
            return true;
        }
        match id {
            "mic.muted" => de_sensors::mic_muted() == Some(true),
            _ => self.now_playing().playing,
        }
    }

    fn cover_accent(&mut self) {
        let wanted = self
            .pkg
            .theme
            .layers
            .iter()
            .any(|l| l.fx.color_from == crate::model::COVER_COLOR);
        if !wanted {
            return;
        }
        let cover = self.now_playing().cover;
        let key = cover
            .as_ref()
            .map_or(0, |d| std::sync::Arc::as_ptr(d) as usize);
        if key != self.accent.0 {
            self.accent = (key, cover.and_then(|d| accent(&d)));
        }
    }

    fn now_playing(&self) -> NowPlaying {
        self.media
            .clone()
            .unwrap_or_else(de_sensors::media::current)
    }

    /// Zeit für Animationen in Sekunden.
    pub fn set_anim_time(&mut self, secs: f64) {
        self.anim_t = secs.max(0.0);
    }

    /// Werte eigener Eigenschaften aus der Bibliothek (fehlende nehmen den Standardwert).
    pub fn set_prop_values(&mut self, values: HashMap<String, String>) {
        self.props = values;
    }

    /// Aktueller Wert einer eigenen Eigenschaft als Text.
    pub fn prop_value(&self, id: &str) -> Option<String> {
        let p = self.pkg.theme.properties.iter().find(|p| p.id == id)?;
        Some(
            self.props
                .get(id)
                .cloned()
                .unwrap_or_else(|| p.default_text()),
        )
    }

    /// Hat das Theme sichtbare Ebenen mit Animation oder Video? Versteckte zählen nicht,
    /// sonst würde ein ruhiges Theme 30-mal pro Sekunde neu gezeichnet.
    pub fn animated(&self) -> bool {
        self.pkg.theme.layers.iter().any(|l| {
            self.shown(l)
                && (l.fx.animated()
                    || matches!(
                        l.layer,
                        Layer::Video { .. } | Layer::Visualizer { .. } | Layer::Particles { .. }
                    )
                    || matches!(l.layer, Layer::Model { spin, .. } if spin > 0.0))
        })
    }

    /// Video-Ebenen: (Ebene, Datei in `assets/`).
    pub fn videos(&self) -> Vec<(usize, String)> {
        self.pkg
            .theme
            .layers
            .iter()
            .enumerate()
            .filter_map(|(i, l)| match &l.layer {
                Layer::Video { src, .. } => Some((i, src.clone())),
                _ => None,
            })
            .collect()
    }

    /// Aktuelles Bild für die Video-Ebene `layer`.
    pub fn set_video_frame(&mut self, layer: usize, frame: image::RgbaImage) {
        self.video_frames.insert(layer, frame);
        self.video_scaled.remove(&layer);
    }

    /// Alle Videobilder vergessen (z. B. nach Änderungen an den Ebenen).
    pub fn clear_video_frames(&mut self) {
        self.video_frames.clear();
        self.video_scaled.clear();
    }

    pub fn package(&self) -> &Package {
        &self.pkg
    }

    /// Zum Bearbeiten (Editor). Skalierte Bilder bleiben zwischengespeichert, solange Datei
    /// und Größe gleich sind.
    pub fn package_mut(&mut self) -> &mut Package {
        if self.images.len() > 64 {
            self.images.clear();
        }
        if self.meshes.len() > 16 {
            self.meshes.clear();
        }
        self.models.clear();
        // Schriften können sich geändert haben.
        self.stamps.clear();
        self.sprites.clear();
        &mut self.pkg
    }

    pub fn set_german(&mut self, german: bool) {
        self.de = german;
    }

    /// Verläufe leeren (z. B. nach dem Öffnen eines anderen Themes).
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn size(&self) -> (u32, u32) {
        (self.pkg.theme.canvas.width, self.pkg.theme.canvas.height)
    }

    /// In einem Vielfachen der Leinwandgröße zeichnen (1 bis 4). Das Bild ist dann so viel
    /// größer; Lage und Größen bleiben Anteile der Leinwand.
    pub fn set_scale(&mut self, scale: f32) {
        let s = if scale.is_finite() {
            scale.clamp(1.0, 4.0)
        } else {
            1.0
        };
        if (s - self.scale).abs() > f32::EPSILON {
            self.scale = s;
            self.video_scaled.clear();
            // Bilder in der alten Größe braucht es nicht mehr.
            self.images.clear();
        }
    }

    /// Größe des gezeichneten Bildes.
    fn px_size(&self) -> (u32, u32) {
        let (w, h) = self.size();
        (
            ((w as f32 * self.scale).round() as u32).max(1),
            ((h as f32 * self.scale).round() as u32).max(1),
        )
    }

    /// Wo der Text der Ebene `i` beim letzten Zeichnen lag (Anteile der Leinwand), wenn sie
    /// Text ist und ohne Drehung oder Bewegung gezeichnet wurde.
    pub fn text_box(&self, i: usize) -> Option<Rect> {
        self.text_boxes.get(&i).copied()
    }

    /// Takt, in dem das Theme neu gezeichnet werden will.
    pub fn refresh_ms(&self) -> u32 {
        let r = self.pkg.theme.canvas.refresh_ms.clamp(100, 60_000);
        if self.animated() { r.min(ANIM_MS) } else { r }
    }

    /// Alle Sensoren, die das Theme braucht (ohne Doppelte).
    pub fn sensors(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .pkg
            .theme
            .layers
            .iter()
            .flat_map(|l| {
                [
                    l.sensor().map(str::to_string),
                    Some(l.fx.rotate_from.clone()).filter(|s| {
                        !s.is_empty() && !crate::model::CLOCK_NEEDLES.contains(&s.as_str())
                    }),
                ]
            })
            .flatten()
            .collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn render(&mut self, values: &Readings, time: &LocalTime) -> RgbaImage {
        self.advance = true;
        self.draw_all(values, time)
    }

    /// Wie `render`, nimmt aber keinen neuen Verlaufswert auf. Für den Editor, der bei jeder
    /// Änderung neu zeichnet.
    pub fn redraw(&mut self, values: &Readings, time: &LocalTime) -> RgbaImage {
        self.advance = false;
        let img = self.draw_all(values, time);
        self.advance = true;
        img
    }

    fn draw_all(&mut self, values: &Readings, time: &LocalTime) -> RgbaImage {
        let (cw, ch) = self.px_size();
        let mut pm = Pixmap::new(cw, ch).expect("Leinwandgröße geprüft");
        pm.fill(color(&self.pkg.theme.canvas.background));
        self.text_boxes.clear();
        self.cover_accent();
        // Ebenen für die Dauer des Zeichnens herausnehmen statt sie jedes Mal zu kopieren
        // (beim Zeichnen wird nur über `e` auf sie zugegriffen).
        let layers = std::mem::take(&mut self.pkg.theme.layers);
        for (i, e) in layers.iter().enumerate() {
            if !self.shown(e) {
                continue;
            }
            let layer = self.bound_layer(e);
            let key = self.key_at(e);
            self.key_angles = (key.rx, key.ry);
            let (alpha, tfs) = self.motion(e, &key, values, time);
            if alpha <= 0.002 {
                continue;
            }
            self.cur_layer = i;
            if alpha >= 0.999 && tfs.len() == 1 && tfs[0].is_identity() {
                self.draw(&mut pm, i, &layer, &e.fx, values, time);
                continue;
            }
            let paint = PixmapPaint {
                opacity: alpha,
                quality: tiny_skia::FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            let sprite_key = match &layer {
                Layer::Image { rect, src, cover } => {
                    Some((src.clone(), *cover, rect_bits(*rect), (cw, ch)))
                }
                _ => None,
            };
            if sprite_key.is_none() || self.sprites.get(&i).map(|s| &s.key) != sprite_key.as_ref() {
                let Some(mut tmp) = Pixmap::new(cw, ch) else {
                    continue;
                };
                self.draw(&mut tmp, i, &layer, &e.fx, values, time);
                // gedreht oder bewegt: der gemessene Kasten passt nicht mehr
                self.text_boxes.remove(&i);
                // Nur den bemalten Ausschnitt verrechnen: Eine kleine bewegte Ebene kostete
                // sonst so viel wie ein Bild in voller Größe.
                let Some(area) = painted(&tmp) else {
                    continue;
                };
                let Some(part) = tmp.as_ref().clone_rect(area) else {
                    continue;
                };
                let Some(key) = sprite_key else {
                    for t in tfs {
                        pm.draw_pixmap(area.x(), area.y(), part.as_ref(), &paint, t, None);
                    }
                    continue;
                };
                self.sprites.insert(i, Sprite { key, area, part });
            }
            let Some(Sprite { area, part, .. }) = self.sprites.get(&i) else {
                continue;
            };
            for t in tfs {
                pm.draw_pixmap(area.x(), area.y(), part.as_ref(), &paint, t, None);
            }
        }
        self.pkg.theme.layers = layers;
        to_rgba(pm)
    }

    /// Sichtbar? (versteckt oder an eine ausgeschaltete Ja/Nein-Eigenschaft gebunden)
    fn shown(&self, e: &LayerEntry) -> bool {
        if e.fx.hidden {
            return false;
        }
        if crate::model::SHOW_IF_BUILTIN.contains(&e.fx.show_if.as_str()) {
            return self.condition(&e.fx.show_if);
        }
        if !e.fx.show_if.is_empty() {
            return self.prop_value(&e.fx.show_if).as_deref() == Some("true");
        }
        true
    }

    /// Ebene mit Farbe und Text aus eigenen Eigenschaften.
    /// Farbe aus der verknüpften Eigenschaft oder vom Cover (Deckkraft bleibt; Flächen werden
    /// abgedunkelt, damit Text darauf lesbar ist).
    fn bound_color(&self, e: &LayerEntry) -> Option<String> {
        if e.fx.color_from != crate::model::COVER_COLOR {
            return self.prop_value(&e.fx.color_from);
        }
        let mut rgb = self.accent.1?;
        let own = match &e.layer {
            Layer::Rect { color, .. }
            | Layer::Bar { color, .. }
            | Layer::Ring { color, .. }
            | Layer::Graph { color, .. }
            | Layer::Visualizer { color, .. }
            | Layer::Particles { color, .. }
            | Layer::Model { color, .. } => color,
            Layer::Text { style, .. }
            | Layer::Sensor { style, .. }
            | Layer::Clock { style, .. } => &style.color,
            _ => return None,
        };
        if matches!(e.layer, Layer::Rect { .. }) {
            rgb = rgb.map(|v| (v as f32 * 0.3) as u8);
        }
        let alpha = parse_color(own).map_or(255, |c| c[3]);
        Some(format!(
            "#{:02x}{:02x}{:02x}{alpha:02x}",
            rgb[0], rgb[1], rgb[2]
        ))
    }

    fn bound_layer(&self, e: &LayerEntry) -> Layer {
        let mut l = e.layer.clone();
        if let Some(c) = self.bound_color(e)
            && parse_color(&c).is_some()
        {
            match &mut l {
                Layer::Rect { color, .. }
                | Layer::Bar { color, .. }
                | Layer::Ring { color, .. }
                | Layer::Graph { color, .. } => *color = c,
                Layer::Text { style, .. }
                | Layer::Sensor { style, .. }
                | Layer::Clock { style, .. } => style.color = c,
                Layer::Visualizer { color, .. }
                | Layer::Particles { color, .. }
                | Layer::Model { color, .. } => *color = c,
                Layer::Image { .. } | Layer::Video { .. } | Layer::Cover { .. } => {}
            }
        }
        if !e.fx.text_from.is_empty()
            && let Some(v) = self.prop_value(&e.fx.text_from)
            && let Layer::Text { text, .. } = &mut l
        {
            *text = v;
        }
        l
    }

    /// Deckkraft und Lage (eine oder zwei Kopien bei Laufschrift) zum aktuellen Zeitpunkt.
    /// Lage aus den Schlüsselbildern zum aktuellen Zeitpunkt (ohne welche: unverändert).
    fn key_at(&self, e: &LayerEntry) -> crate::anim::Key {
        let d = self.pkg.theme.canvas.duration.max(0.1) as f64;
        // Die Zeitleiste läuft in Schleife; der allerletzte Moment gehört noch zu ihr.
        let mut t = self.anim_t % d;
        if t == 0.0 && self.anim_t > 0.0 {
            t = d;
        }
        crate::anim::sample(&e.fx.keys, t as f32)
    }

    fn motion(
        &self,
        e: &LayerEntry,
        key: &crate::anim::Key,
        values: &Readings,
        t: &LocalTime,
    ) -> (f32, Vec<Transform>) {
        let fx = &e.fx;
        let (cw, ch) = self.px_size();
        let (cw, ch) = (cw as f32, ch as f32);
        let (x, y, w, h) = self.px(&e.layer_rect());
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let mut alpha = fx.opacity.clamp(0.0, 1.0);
        if !fx.opacity_from.is_empty()
            && let Some(p) = self
                .pkg
                .theme
                .properties
                .iter()
                .find(|p| p.id == fx.opacity_from)
            && let PropKind::Slider { min, max, .. } = p.kind
            && let Some(v) = self.prop_value(&p.id).and_then(|v| v.parse::<f64>().ok())
            && max > min
        {
            alpha *= ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
        }
        let period = fx.period.max(0.05) as f64;
        let ph = (self.anim_t / period).fract() as f32;
        let tau = std::f32::consts::TAU;
        let amt = fx.amount.clamp(0.0, 1.0);
        let mut angle = fx.rotate + needle_angle(fx, values, t);
        let mut scale = 1.0f32;
        let (mut dx, mut dy) = (0.0f32, 0.0f32);
        let mut copies: Vec<(f32, f32)> = vec![(0.0, 0.0)];
        match fx.anim {
            Anim::None => {}
            Anim::Pulse => alpha *= 1.0 - amt * (0.5 - 0.5 * (tau * ph).cos()),
            Anim::Blink => {
                if ph >= 0.5 {
                    alpha *= 1.0 - amt.max(0.01);
                }
            }
            Anim::Spin => angle += 360.0 * ph,
            Anim::ScrollLeft => copies = vec![(-ph * cw, 0.0), (cw - ph * cw, 0.0)],
            Anim::ScrollRight => copies = vec![(ph * cw, 0.0), (ph * cw - cw, 0.0)],
            Anim::ScrollUp => copies = vec![(0.0, -ph * ch), (0.0, ch - ph * ch)],
            Anim::ScrollDown => copies = vec![(0.0, ph * ch), (0.0, ph * ch - ch)],
            Anim::Shake => {
                let a = amt * 12.0;
                dx = a * (tau * ph * 7.0).sin();
                dy = a * (tau * ph * 5.0).cos();
            }
            Anim::Float => dy = amt * 0.25 * h * (tau * ph).sin(),
            Anim::Breathe => scale = 1.0 + amt * 0.25 * (tau * ph).sin(),
        }
        alpha *= key.opacity;
        angle += key.rotate;
        dx += key.x * cw;
        dy += key.y * ch;
        let base = Transform::from_rotate_at(angle, cx, cy).pre_concat(
            Transform::from_translate(cx, cy)
                .pre_scale(scale * key.sx, scale * key.sy)
                .pre_translate(-cx, -cy),
        );
        let tfs = copies
            .into_iter()
            .map(|(ox, oy)| base.post_translate(dx + ox, dy + oy))
            .collect();
        (alpha, tfs)
    }

    fn px(&self, r: &Rect) -> (f32, f32, f32, f32) {
        let (cw, ch) = self.px_size();
        (
            r.x * cw as f32,
            r.y * ch as f32,
            r.w * cw as f32,
            r.h * ch as f32,
        )
    }

    fn draw(
        &mut self,
        pm: &mut Pixmap,
        i: usize,
        l: &Layer,
        fx: &Fx,
        values: &Readings,
        t: &LocalTime,
    ) {
        let ch = self.px_size().1 as f32;
        match l {
            Layer::Model {
                rect,
                src,
                color: c,
                rx,
                ry,
                rz,
                spin,
                wire,
            } => {
                let turn = if *spin > 0.0 {
                    ((self.anim_t / *spin as f64).fract() * 360.0) as f32
                } else {
                    0.0
                };
                let view = crate::mesh::View {
                    rx: rx + self.key_angles.0,
                    ry: ry + self.key_angles.1 + turn,
                    rz: *rz,
                };
                self.model(pm, i, rect, src, view, c, *wire);
            }
            Layer::Rect {
                rect,
                color: c,
                radius,
            } => {
                let (x, y, w, h) = self.px(rect);
                fill_round(pm, x, y, w, h, radius * ch, color(c));
            }
            Layer::Image { rect, src, cover } => {
                let (x, y, w, h) = self.px(rect);
                let (iw, ih) = (w.round() as u32, h.round() as u32);
                let img = self
                    .images
                    .entry((src.clone(), iw, ih, *cover))
                    .or_insert_with(|| {
                        let bytes = self.pkg.assets.get(src)?;
                        scaled_image(bytes, iw, ih, *cover)
                    })
                    .as_ref();
                if let Some(img) = img {
                    let ox = x + (w - img.width() as f32) / 2.0;
                    let oy = y + (h - img.height() as f32) / 2.0;
                    blit_over(pm, ox.round() as i32, oy.round() as i32, img);
                }
            }
            Layer::Video {
                rect,
                src: _,
                cover,
                poster,
                crop,
                rotate,
            } => {
                let (x, y, w, h) = self.px(rect);
                let (iw, ih) = (w.round() as u32, h.round() as u32);
                // Videobild: einmal je neuem Bild gedreht und skaliert, ohne Kopie gezeichnet.
                if let Some(f) = self.video_frames.get(&i) {
                    let key: VideoKey = (iw, ih, *cover, crop.map(rect_bits), *rotate);
                    if self.video_scaled.get(&i).is_none_or(|(k, _)| *k != key) {
                        let img = video_image(f, crop.as_ref(), *rotate, iw, ih, *cover);
                        self.video_scaled.insert(i, (key, img));
                    }
                    if let Some((_, Some(img))) = self.video_scaled.get(&i) {
                        let ox = x + (w - img.width() as f32) / 2.0;
                        let oy = y + (h - img.height() as f32) / 2.0;
                        blit_over(pm, ox.round() as i32, oy.round() as i32, img);
                    }
                    return;
                }
                let img = poster.as_ref().and_then(|p| {
                    self.images
                        .entry((p.clone(), iw, ih, *cover))
                        .or_insert_with(|| {
                            let bytes = self.pkg.assets.get(p)?;
                            scaled_image(bytes, iw, ih, *cover)
                        })
                        .clone()
                });
                match img {
                    Some(img) => {
                        let ox = x + (w - img.width() as f32) / 2.0;
                        let oy = y + (h - img.height() as f32) / 2.0;
                        blit_over(pm, ox.round() as i32, oy.round() as i32, &img);
                    }
                    None => fill_round(pm, x, y, w, h, 0.0, color("#000000")),
                }
            }
            Layer::Cover { rect, radius } => self.cover(pm, i, rect, *radius),
            Layer::Visualizer {
                rect,
                color: c,
                bars,
                response,
            } => self.visualizer(
                pm,
                rect,
                color(c),
                (*bars).clamp(1, 64) as usize,
                eq_style(response),
            ),
            Layer::Particles {
                rect,
                effect,
                color: c,
                amount,
                speed,
                size,
            } => {
                let px = self.px(rect);
                particles(
                    pm,
                    px,
                    effect,
                    color(c),
                    (*amount).clamp(1, 300),
                    self.anim_t * (*speed).clamp(10, 400) as f64 / 100.0,
                    ch * (*size).clamp(25, 400) as f32 / 100.0,
                );
            }
            Layer::Text { rect, text, style } => {
                let text = system_texts(text, self.de);
                let mut text = self.media_texts(text);
                if text.contains("{mic.state}") {
                    let muted = self.media.is_some()
                        || self.show_all
                        || de_sensors::mic_muted() == Some(true);
                    let word = match (muted, self.de) {
                        (true, true) => "Mikro stumm",
                        (true, false) => "Mic muted",
                        (false, true) => "Mikro an",
                        (false, false) => "Mic on",
                    };
                    text = text.replace("{mic.state}", word).into();
                }
                self.text_cached(pm, rect, &text, style)
            }
            Layer::Sensor {
                rect,
                sensor,
                format,
                prefix,
                suffix,
                style,
            } => {
                let v = match values.get(sensor) {
                    None => "–".to_string(),
                    Some(v) => format.apply(*v, self.de, || match de_sensors::unit_of(sensor) {
                        Some(u) => de_sensors::format(*v, u, self.de),
                        None => format!("{v:.0}"),
                    }),
                };
                let rate = values.get(sensor).and_then(|v| format.rate(*v, suffix));
                let (v, suffix) = rate.unwrap_or_else(|| (v, suffix.clone()));
                let w = fx.pad.min(32) as usize;
                self.text_cached(pm, rect, &format!("{prefix}{v:>w$}{suffix}"), style);
            }
            Layer::Clock {
                rect,
                format,
                style,
            } => {
                let s = clock::format(t, *format, self.de);
                self.text_cached(pm, rect, &s, style);
            }
            Layer::Bar {
                rect,
                sensor,
                min,
                max,
                color: c,
                background,
                radius,
                vertical,
            } => {
                let (x, y, w, h) = self.px(rect);
                let r = radius * ch;
                let f = fraction(values.get(sensor), *min, *max);
                if fx.segments > 0 {
                    bar_segments(
                        pm,
                        (x, y, w, h),
                        f,
                        *vertical,
                        fx,
                        color(c),
                        color(background),
                    );
                    return;
                }
                fill_round(pm, x, y, w, h, r, color(background));
                if f > 0.0 && fx.reverse {
                    if *vertical {
                        fill_round(pm, x, y, w, h * f, r.min(h * f / 2.0), color(c));
                    } else {
                        let fw = w * f;
                        fill_round(pm, x + w - fw, y, fw, h, r.min(fw / 2.0), color(c));
                    }
                } else if f > 0.0 {
                    if *vertical {
                        let fh = h * f;
                        fill_round(pm, x, y + h - fh, w, fh, r.min(fh / 2.0), color(c));
                    } else {
                        let fw = w * f;
                        fill_round(pm, x, y, fw, h, r.min(fw / 2.0), color(c));
                    }
                }
            }
            Layer::Ring {
                rect,
                sensor,
                min,
                max,
                color: c,
                background,
                thickness,
                start,
                sweep,
            } => {
                let (x, y, w, h) = self.px(rect);
                let th = thickness * ch;
                let radius = (w.min(h) - th) / 2.0;
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                let f = fraction(values.get(sensor), *min, *max);
                let cap = if fx.square || fx.segments > 0 {
                    LineCap::Butt
                } else {
                    LineCap::Round
                };
                if fx.segments > 0 {
                    // Blöcke mit Lücken; leuchten, so weit der Wert reicht.
                    let n = fx.segments.min(360);
                    let step = sweep / n as f32;
                    let gap = step * 0.2;
                    let lit = (f * n as f32).round() as u32;
                    for k in 0..n {
                        let c0 = if k < lit { color(c) } else { color(background) };
                        let a = start + step * k as f32;
                        arc_cap(pm, cx, cy, radius, a, step - gap, th, c0, cap);
                    }
                } else {
                    arc_cap(
                        pm,
                        cx,
                        cy,
                        radius,
                        *start,
                        *sweep,
                        th,
                        color(background),
                        cap,
                    );
                    if f > 0.0 {
                        arc_cap(pm, cx, cy, radius, *start, sweep * f, th, color(c), cap);
                    }
                }
            }
            Layer::Graph {
                rect,
                sensor,
                min,
                max,
                color: c,
                points,
            } => {
                let (x, y, w, h) = self.px(rect);
                let hist = self.history.entry(i).or_default();
                if let Some(v) = values
                    .get(sensor)
                    .filter(|_| self.advance || hist.is_empty())
                {
                    hist.push_back(*v);
                    while hist.len() > *points as usize {
                        hist.pop_front();
                    }
                }
                if hist.len() >= 2 {
                    let step = w / (*points as f32 - 1.0).max(1.0);
                    let x0 = x + w - step * (hist.len() - 1) as f32;
                    let pt = |k: usize, v: f64| {
                        let f = fraction(Some(&v), *min, *max);
                        (x0 + step * k as f32, y + h - h * f)
                    };
                    let mut line = PathBuilder::new();
                    let mut area = PathBuilder::new();
                    area.move_to(x0, y + h);
                    for (k, v) in hist.iter().enumerate() {
                        let (px, py) = pt(k, *v);
                        if k == 0 {
                            line.move_to(px, py);
                        } else {
                            line.line_to(px, py);
                        }
                        area.line_to(px, py);
                    }
                    area.line_to(x + w, y + h);
                    area.close();
                    let col = color(c);
                    let fill = if fx.fill.is_empty() {
                        let mut f = col;
                        f.set_alpha(col.alpha() * 0.25);
                        f
                    } else {
                        color(&fx.fill)
                    };
                    if let Some(p) = area.finish() {
                        pm.fill_path(
                            &p,
                            &paint(fill),
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                    if let Some(p) = line.finish() {
                        let lw = if fx.line_width > 0.0 {
                            (fx.line_width * ch).max(1.0)
                        } else {
                            (ch * 0.008).max(1.5)
                        };
                        let stroke = Stroke {
                            width: lw,
                            line_cap: LineCap::Round,
                            ..Default::default()
                        };
                        pm.stroke_path(&p, &paint(col), &stroke, Transform::identity(), None);
                    }
                }
                // Rahmen um den Verlauf (wie bei TURZX-Diagrammen).
                if !fx.border.is_empty() && fx.border_width > 0.0 {
                    let bw = (fx.border_width * ch).max(1.0);
                    if let Some(r) = tiny_skia::Rect::from_xywh(
                        x + bw / 2.0,
                        y + bw / 2.0,
                        (w - bw).max(1.0),
                        (h - bw).max(1.0),
                    ) {
                        let p = PathBuilder::from_rect(r);
                        let stroke = Stroke {
                            width: bw,
                            ..Default::default()
                        };
                        pm.stroke_path(
                            &p,
                            &paint(color(&fx.border)),
                            &stroke,
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
        }
    }

    /// Eine Zeile Text, senkrecht mittig in `rect`. Zu breiter Text wird kleiner gezeichnet.
    /// Wie [`Self::text`], aber mit fertig gerastertem Text aus dem Zwischenspeicher, solange
    /// sich Text, Stil, Lage und Größe nicht ändern. Gleiches Ergebnis: Schrift wird ohnehin
    /// mit „darüberlegen“ (vormultipliziert) auf die Leinwand gemischt.
    #[allow(clippy::too_many_arguments)]
    fn model(
        &mut self,
        pm: &mut Pixmap,
        layer: usize,
        rect: &Rect,
        src: &str,
        view: crate::mesh::View,
        color: &str,
        wire: bool,
    ) {
        let (x, y, w, h) = self.px(rect);
        let side = |v: f32| v.round().clamp(0.0, MAX_IMAGE_SIDE as f32) as u32;
        let (w, h) = (side(w), side(h));
        if w == 0 || h == 0 {
            return;
        }
        let c = parse_color(color).unwrap_or([255; 4]);
        let tenth = |a: f32| (a.rem_euclid(360.0) * 10.0).round() as i32;
        let angles = [tenth(view.rx), tenth(view.ry), tenth(view.rz)];
        let key: ModelKey = (src.to_string(), w, h, c, wire, angles);
        if self.models.get(&layer).is_none_or(|(k, _)| *k != key) {
            let mesh = self.meshes.entry(src.to_string()).or_insert_with(|| {
                match src.strip_prefix(crate::mesh::BUILTIN) {
                    Some(shape) => crate::mesh::builtin(shape),
                    None => crate::mesh::load(src, self.pkg.assets.get(src)?).ok(),
                }
            });
            let img = mesh.as_ref().and_then(|m| {
                let data = crate::mesh::render(m, w, h, view, c, wire);
                Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
            });
            self.models.insert(layer, (key, img));
        }
        if let Some((_, Some(img))) = self.models.get(&layer) {
            blit_over(pm, x.round() as i32, y.round() as i32, img);
        }
    }

    fn visualizer(&mut self, pm: &mut Pixmap, rect: &Rect, c: Color, bars: usize, style: EqStyle) {
        let (x, y, w, h) = self.px(rect);
        let all: [f32; de_sensors::spectrum::BANDS] = if self.media.is_some() || self.show_all {
            // Beispiel für Vorschaubild und Editor.
            std::array::from_fn(|i| {
                let t = i as f64 * 0.35 + self.anim_t * 4.0;
                (0.45 + 0.35 * t.sin() * (t * 0.37).cos()) as f32
            })
        } else if style == EqStyle::Direct {
            de_sensors::spectrum::levels()
        } else {
            let raw = de_sensors::spectrum::raw_levels();
            if style == EqStyle::Hard {
                raw
            } else {
                let now = std::time::Instant::now();
                let (last, shown) = self
                    .eq
                    .entry(self.cur_layer)
                    .or_insert((now, [0.0; de_sensors::spectrum::BANDS]));
                smooth(shown, &raw, now.duration_since(*last).as_secs_f32());
                *last = now;
                *shown
            }
        };
        let slot = w / bars as f32;
        for i in 0..bars {
            let a = i * all.len() / bars;
            let z = ((i + 1) * all.len() / bars).max(a + 1).min(all.len());
            let v = all[a..z].iter().fold(0.0f32, |m, v| m.max(*v));
            let bw = slot * 0.7;
            let bh = (v * h).max(bw.min(h * 0.04));
            fill_round(
                pm,
                x + i as f32 * slot + slot * 0.15,
                y + h - bh,
                bw,
                bh,
                bw * 0.3,
                c,
            );
        }
    }

    fn media_texts<'a>(&self, text: Cow<'a, str>) -> Cow<'a, str> {
        if !text.contains("{media.") {
            return text;
        }
        let m = self.now_playing();
        let now = std::time::Instant::now();
        let mut s = text.into_owned();
        for key in de_sensors::media::TEXT_KEYS {
            let token = format!("{{{key}}}");
            if s.contains(&token) {
                s = s.replace(&token, &m.text(key, now).unwrap_or_default());
            }
        }
        s.into()
    }

    /// Cover mittig beschnitten; ohne Cover eine ruhige Fläche mit Notenzeichen.
    fn cover(&mut self, pm: &mut Pixmap, layer: usize, rect: &Rect, radius: f32) {
        let (x, y, w, h) = self.px(rect);
        let (iw, ih) = (w.round() as u32, h.round() as u32);
        let r = (radius * self.px_size().1 as f32).clamp(0.0, w.min(h) / 2.0);
        let data = self.now_playing().cover;
        let key = (
            data.as_ref()
                .map_or(0, |d| std::sync::Arc::as_ptr(d) as usize),
            iw,
            ih,
            r.to_bits(),
        );
        if self.covers.get(&layer).is_none_or(|c| c.0 != key) {
            let img = data
                .and_then(|d| scaled_image(&d, iw, ih, true))
                .map(|mut img| {
                    round_corners(&mut img, r);
                    img
                });
            self.covers.insert(layer, (key, img));
        }
        if let Some((_, Some(img))) = self.covers.get(&layer) {
            blit_over(pm, x.round() as i32, y.round() as i32, img);
            return;
        }
        fill_round(pm, x, y, w, h, r, color("#ffffff1a"));
        // Notenzeichen aus Formen, damit es ohne Schrift geht.
        let u = w.min(h) / 10.0;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let c = color("#ffffff66");
        fill_round(pm, cx - 2.0 * u, cy + 0.8 * u, 2.2 * u, 1.6 * u, 0.8 * u, c);
        fill_round(pm, cx - 0.2 * u, cy - 2.4 * u, 0.5 * u, 4.0 * u, 0.0, c);
        fill_round(pm, cx - 0.2 * u, cy - 2.4 * u, 1.9 * u, 0.9 * u, 0.3 * u, c);
    }

    fn text_cached(&mut self, pm: &mut Pixmap, rect: &Rect, text: &str, style: &TextStyle) {
        let layer = self.cur_layer;
        let (rb, size) = (rect_bits(*rect), (pm.width(), pm.height()));
        let same =
            |k: &StampKey| k.text == text && k.style == *style && k.rect == rb && k.size == size;
        if self.stamps.get(&layer).is_none_or(|s| !same(&s.key)) {
            let key = StampKey {
                text: text.to_string(),
                style: style.clone(),
                rect: rb,
                size,
            };
            let Some(mut scratch) = Pixmap::new(pm.width(), pm.height()) else {
                self.text(pm, rect, text, style);
                return;
            };
            let before = self.text_boxes.remove(&layer);
            self.text(&mut scratch, rect, text, style);
            let text_box = self.text_boxes.remove(&layer);
            if let Some(b) = before {
                self.text_boxes.insert(layer, b);
            }
            let (x, y, img) = crop_ink(&scratch);
            self.stamps.insert(
                layer,
                Stamp {
                    key,
                    x,
                    y,
                    img,
                    text_box,
                },
            );
        }
        let Some(s) = self.stamps.get(&layer) else {
            return;
        };
        if let Some(img) = &s.img {
            blit_over(pm, s.x, s.y, img);
        }
        if let Some(r) = s.text_box {
            let (cw, ch) = self.px_size();
            let (cw, ch) = (cw as f32, ch as f32);
            self.note_text_box([r.x * cw, r.y * ch, (r.x + r.w) * cw, (r.y + r.h) * ch]);
        }
    }

    fn text(&mut self, pm: &mut Pixmap, rect: &Rect, text: &str, style: &TextStyle) {
        let (x, y, w, h) = self.px(rect);
        let ch = self.px_size().1 as f32;
        let col = parse_color(&style.color).unwrap_or([255, 255, 255, 255]);
        if style.gdi {
            let ax = match style.align {
                Align::Left => x,
                Align::Center => x + w / 2.0,
                Align::Right => x + w,
            };
            let em = style.size * ch;
            let data = self.pkg.assets.get(&style.font).map(|v| v.as_slice());
            if let Some(b) = crate::gdi::draw(
                pm,
                ax,
                y,
                style.align,
                text,
                &style.font,
                data,
                style.bold,
                em,
                col,
                parse_color(&style.gradient).map(|c| (c, style.gradient_dir)),
            ) {
                self.note_text_box(b);
                return;
            }
        }
        let assets = &self.pkg.assets;
        let fonts = &mut self.fonts;
        let Some(font) = fonts.get(&style.font, style.bold, &|n: &str| assets.get(n).cloned())
        else {
            return;
        };
        // Zeichen, die die Schrift nicht hat (z. B. Chinesisch in Arial), aus einer Ersatzschrift.
        let mut fallback: Option<Vec<Arc<FontVec>>> = None;
        let runs: Vec<(Arc<FontVec>, char)> = text
            .chars()
            .map(|c| {
                if c.is_whitespace() || font.glyph_id(c).0 != 0 {
                    return (font.clone(), c);
                }
                let list = fallback.get_or_insert_with(|| {
                    FALLBACK
                        .iter()
                        .filter_map(|f| fonts.get(f, style.bold, &|_| None))
                        .collect()
                });
                let f = list
                    .iter()
                    .find(|f| f.glyph_id(c).0 != 0)
                    .cloned()
                    .unwrap_or_else(|| font.clone());
                (f, c)
            })
            .collect();
        // ab_glyph misst in „Pixel pro Höhe von Ober- bis Unterlänge“; size ist die Em-Höhe.
        let mut size = style.size * ch;
        let scale_for =
            |f: &FontVec, size: f32| f.pt_to_px_scale(size * 0.75).unwrap_or(PxScale::from(size));
        let width = |size: f32| -> f32 {
            let mut prev: Option<(&Arc<FontVec>, GlyphId)> = None;
            let mut wsum = 0.0;
            for (f, c) in &runs {
                let sf = f.as_scaled(scale_for(f, size));
                let id = sf.glyph_id(*c);
                if let Some((pf, p)) = prev
                    && Arc::ptr_eq(pf, f)
                {
                    wsum += sf.kern(p, id);
                }
                wsum += sf.h_advance(id);
                prev = Some((f, id));
            }
            wsum
        };
        let mut tw = width(size);
        if tw > w && tw > 0.0 && !style.gdi {
            size *= w / tw;
            tw = width(size);
        }
        let sf = font.as_scaled(scale_for(&font, size));
        let (ascent, descent) = (sf.ascent(), sf.descent());
        // Grundlinie so, dass die Schrift (Ober- bis Unterlänge) mittig sitzt.
        let mut baseline = y + (h + ascent + descent) / 2.0;
        // GDI+-Ersatz: 1/6 Em Innenabstand, Grundlinie eine Windows-Oberlänge unter `y`.
        let pad = if style.gdi { size / 6.0 } else { 0.0 };
        if style.gdi {
            let win =
                crate::font::Metrics::of(font.as_slice()).map_or(ascent / size, |m| m.win_ascent);
            baseline = y + win * size;
        }
        let mut pen = match style.align {
            Align::Left => x + pad,
            Align::Center => x + (w - tw) / 2.0,
            Align::Right => x + w - tw - pad,
        };
        // Farbverlauf über den Textkasten (wie GDI+: Breite mit Innenabstand, Zeilenhöhe).
        let grad = parse_color(&style.gradient).map(|c2| {
            let line = if style.gdi {
                crate::font::Metrics::of(font.as_slice())
                    .map_or(ascent - descent, |m| (m.win_ascent + m.win_descent) * size)
            } else {
                ascent - descent
            };
            let top = if style.gdi { y } else { baseline - ascent };
            Gradient {
                x: pen - pad,
                y: top,
                w: (tw + 2.0 * pad).max(1.0),
                h: line.max(1.0),
                from: col,
                to: c2,
                dir: style.gradient_dir,
            }
        });
        let mut prev: Option<(&Arc<FontVec>, GlyphId)> = None;
        let mut ink: Option<[f32; 4]> = None;
        for (f, c) in &runs {
            let sf = f.as_scaled(scale_for(f, size));
            let id = sf.glyph_id(*c);
            if let Some((pf, p)) = prev
                && Arc::ptr_eq(pf, f)
            {
                pen += sf.kern(p, id);
            }
            let glyph = id.with_scale_and_position(sf.scale(), ab_glyph::point(pen, baseline));
            if let Some(out) = f.outline_glyph(glyph) {
                let bb = out.px_bounds();
                ink = Some(match ink {
                    None => [bb.min.x, bb.min.y, bb.max.x, bb.max.y],
                    Some(k) => [
                        k[0].min(bb.min.x),
                        k[1].min(bb.min.y),
                        k[2].max(bb.max.x),
                        k[3].max(bb.max.y),
                    ],
                });
                let (gw, gh) = (bb.width() as usize, bb.height() as usize);
                if gw > 0 && gh > 0 {
                    let mut mask = vec![0u8; gw * gh];
                    out.draw(|gx, gy, cov| {
                        let i = gy as usize * gw + gx as usize;
                        if i < mask.len() {
                            mask[i] = (cov.clamp(0.0, 1.0) * 255.0) as u8;
                        }
                    });
                    match &grad {
                        Some(gr) => blend_mask_with(
                            pm,
                            bb.min.x as i32,
                            bb.min.y as i32,
                            gw,
                            gh,
                            &mask,
                            &|px, py| gr.at(px, py),
                        ),
                        None => {
                            blend_mask(pm, bb.min.x as i32, bb.min.y as i32, gw, gh, &mask, col)
                        }
                    }
                }
            }
            pen += sf.h_advance(id);
            prev = Some((f, id));
        }
        if let Some(b) = ink {
            self.note_text_box(b);
        }
    }

    /// Gezeichneten Textkasten (Pixel: links, oben, rechts, unten) für die aktuelle Ebene merken.
    fn note_text_box(&mut self, b: [f32; 4]) {
        let (cw, ch) = self.px_size();
        let (cw, ch) = (cw as f32, ch as f32);
        if b[2] <= b[0] || b[3] <= b[1] {
            return;
        }
        let r = Rect {
            x: b[0] / cw,
            y: b[1] / ch,
            w: (b[2] - b[0]) / cw,
            h: (b[3] - b[1]) / ch,
        };
        self.text_boxes
            .entry(self.cur_layer)
            .and_modify(|k| {
                let (x1, y1) = ((k.x + k.w).max(r.x + r.w), (k.y + k.h).max(r.y + r.h));
                k.x = k.x.min(r.x);
                k.y = k.y.min(r.y);
                k.w = x1 - k.x;
                k.h = y1 - k.y;
            })
            .or_insert(r);
    }
}

/// Ausschnitt eines Videobilds (Anteile, auf das Bild begrenzt).
/// Größe, füllen, Ausschnitt (als Bits) und Drehung, für die ein Videobild eingepasst wurde.
type VideoKey = (u32, u32, bool, Option<[u32; 4]>, u16);

fn rect_bits(r: Rect) -> [u32; 4] {
    [r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.h.to_bits()]
}

/// Videobild ausschneiden, drehen (im Uhrzeigersinn) und auf `w`×`h` einpassen.
fn video_image(
    f: &image::RgbaImage,
    crop: Option<&Rect>,
    rotate: u16,
    w: u32,
    h: u32,
    cover: bool,
) -> Option<Pixmap> {
    let cut;
    let f = match crop {
        Some(c) => {
            cut = crop_frame(f, c);
            &cut
        }
        None => f,
    };
    // Häufigster Fall (gedrehtes Video füllt die Ebene genau): in einem Durchgang drehen.
    if matches!(rotate, 90 | 270) && (f.height(), f.width()) == (w, h) {
        return rotated_pixmap(f, rotate);
    }
    let turned = match rotate {
        90 => image::imageops::rotate90(f),
        180 => image::imageops::rotate180(f),
        270 => image::imageops::rotate270(f),
        _ => return scale_rgba(f, w, h, cover),
    };
    scale_rgba(&turned, w, h, cover)
}

/// Dreht ein Videobild um 90° oder 270° direkt in eine Pixmap (Videos sind deckend, darum
/// ist Vormultiplizieren nicht nötig; halbdurchsichtige Pixel werden trotzdem umgerechnet).
fn rotated_pixmap(f: &image::RgbaImage, rotate: u16) -> Option<Pixmap> {
    let (fw, fh) = (f.width() as usize, f.height() as usize);
    let mut pm = Pixmap::new(fh as u32, fw as u32)?;
    let src = f.as_raw().as_chunks::<4>().0;
    let dst = pm.data_mut().as_chunks_mut::<4>().0;
    // Ziel: Breite fh, Höhe fw.
    for (ty, row) in dst.chunks_exact_mut(fh).enumerate() {
        for (tx, d) in row.iter_mut().enumerate() {
            let (sx, sy) = if rotate == 90 {
                (ty, fh - 1 - tx)
            } else {
                (fw - 1 - ty, tx)
            };
            let p = src[sy * fw + sx];
            *d = if p[3] == 255 {
                p
            } else {
                let a = p[3] as u32;
                let m = |c: u8| (c as u32 * a / 255) as u8;
                [m(p[0]), m(p[1]), m(p[2]), p[3]]
            };
        }
    }
    Some(pm)
}

/// Setzt `{cpu.name}`, `{gpu.name}` und `{mem.name}` (Namen dieses PCs) in einen Text ein.
/// Auffälligste Farbe eines Covers, hell genug für dunklen Grund.
fn accent(data: &[u8]) -> Option<[u8; 3]> {
    let img = image::load_from_memory(data)
        .ok()?
        .thumbnail(32, 32)
        .to_rgb8();
    let mut sum = [0.0f32; 3];
    let mut total = 0.0;
    for p in img.pixels() {
        let (max, min) = (
            *p.0.iter().max().unwrap_or(&0) as f32,
            *p.0.iter().min().unwrap_or(&0) as f32,
        );
        // Kräftige, nicht zu dunkle Farben zählen viel, Grau und Schwarz kaum.
        let weight = ((max - min) / 255.0).powi(2) * (max / 255.0) + 0.001;
        for (s, v) in sum.iter_mut().zip(p.0) {
            *s += v as f32 * weight;
        }
        total += weight;
    }
    let mut rgb = sum.map(|s| s / total);
    let max = rgb.iter().fold(1.0f32, |a, b| a.max(*b));
    if max < 200.0 {
        rgb = rgb.map(|v| v * 200.0 / max);
    }
    Some(rgb.map(|v| v.round() as u8))
}

/// Ecken eines vormultiplizierten Bilds rund schneiden (geglättet).
fn round_corners(img: &mut Pixmap, r: f32) {
    if r <= 0.0 {
        return;
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    for (i, px) in img.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        let dx = (r - x).max(x - (w as f32 - r)).max(0.0);
        let dy = (r - y).max(y - (h as f32 - r)).max(0.0);
        if dx > 0.0 && dy > 0.0 {
            let a = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            px.iter_mut().for_each(|c| *c = (*c as f32 * a) as u8);
        }
    }
}

fn system_texts(text: &str, de: bool) -> std::borrow::Cow<'_, str> {
    if !text.contains('{') {
        return text.into();
    }
    let mut s = text.to_string();
    for key in ["cpu.name", "gpu.name", "mem.name"] {
        let token = format!("{{{key}}}");
        if s.contains(&token) {
            s = s.replace(&token, &de_sensors::system_text(key).unwrap_or_default());
        }
    }
    for key in ["weather.text", "weather.condition", "weather.place"] {
        let token = format!("{{{key}}}");
        if s.contains(&token) {
            let v = de_sensors::weather::text(key, de).unwrap_or_else(|| "–".into());
            s = s.replace(&token, &v);
        }
    }
    s.into()
}

fn crop_frame(f: &image::RgbaImage, c: &Rect) -> image::RgbaImage {
    let (fw, fh) = (f.width() as f32, f.height() as f32);
    let x = (c.x * fw).round().clamp(0.0, fw - 1.0) as u32;
    let y = (c.y * fh).round().clamp(0.0, fh - 1.0) as u32;
    let w = ((c.w * fw).round() as u32).clamp(1, f.width() - x);
    let h = ((c.h * fh).round() as u32).clamp(1, f.height() - y);
    image::imageops::crop_imm(f, x, y, w, h).to_image()
}

/// Ersatzschriften für fehlende Zeichen, in dieser Reihenfolge (alle in Windows enthalten).
const FALLBACK: [&str; 5] = [
    "Microsoft YaHei",
    "Yu Gothic",
    "Malgun Gothic",
    "Segoe UI Symbol",
    "Segoe UI Emoji",
];

fn fraction(v: Option<&f64>, min: f64, max: f64) -> f32 {
    match v {
        Some(v) if max > min => ((v - min) / (max - min)).clamp(0.0, 1.0) as f32,
        _ => 0.0,
    }
}

fn color(s: &str) -> Color {
    let [r, g, b, a] = parse_color(s).unwrap_or([255, 0, 255, 255]);
    Color::from_rgba8(r, g, b, a)
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

/// Fester „Zufall“ 0..1 je Teilchen und Zweck: So sieht jedes Bild zur selben Zeit gleich aus.
fn noise(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 13;
    (x % 10_000) as f32 / 10_000.0
}

/// Regen, Schnee oder Blätter im Rechteck `(x, y, w, h)`. `t` ist die Zeit in Sekunden,
/// `unit` die Bezugshöhe für die Größe der Teilchen.
fn particles(
    pm: &mut Pixmap,
    (x, y, w, h): (f32, f32, f32, f32),
    effect: &str,
    c: Color,
    amount: u32,
    t: f64,
    unit: f32,
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    // Anteil der Höhe je Sekunde.
    let fall = match effect {
        "rain" => 1.3,
        "snow" => 0.14,
        _ => 0.11,
    };
    for i in 0..amount {
        // Nahe Teilchen sind größer und schneller.
        let near = 0.5 + noise(i, 1) * 0.8;
        let p = (noise(i, 2) as f64 + t * (fall * near) as f64).fract() as f32;
        let sway = (t as f32 * (0.6 + noise(i, 3)) + noise(i, 4) * std::f32::consts::TAU).sin();
        let mut alpha = c.alpha() * (0.45 + 0.55 * (near - 0.5) / 0.8);
        // Oben ein- und unten ausblenden statt aufzutauchen.
        alpha *= (p * 12.0).min((1.0 - p) * 12.0).clamp(0.0, 1.0);
        let mut own = c;
        own.set_alpha(alpha.clamp(0.0, 1.0));
        paint.set_color(own);
        let px = x + noise(i, 5) * w;
        let py = y + p * h;
        let mut path = PathBuilder::new();
        match effect {
            "rain" => {
                let len = unit * 0.05 * near;
                path.move_to(px - p * w * 0.04, py);
                path.line_to(px - p * w * 0.04 - len * 0.18, py + len);
                if let Some(path) = path.finish() {
                    let stroke = Stroke {
                        width: (unit * 0.003 * near).max(1.0),
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
            "snow" => {
                let r = (unit * 0.008 * near).max(1.0);
                path.push_circle(px + sway * unit * 0.02, py, r);
                if let Some(path) = path.finish() {
                    pm.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            _ => {
                // Blatt: zwei Bögen mit Spitzen, taumelt beim Fallen.
                let r = unit * 0.022 * near;
                path.move_to(-r, 0.0);
                path.quad_to(0.0, -r * 0.8, r, 0.0);
                path.quad_to(0.0, r * 0.8, -r, 0.0);
                path.close();
                // Leicht verschiedene Töne.
                let shade = 0.75 + noise(i, 6) * 0.25;
                if let Some(tone) = Color::from_rgba(
                    own.red() * shade,
                    own.green() * shade,
                    own.blue(),
                    own.alpha(),
                ) {
                    paint.set_color(tone);
                }
                let turn = noise(i, 7) * 360.0 + sway * 70.0;
                let place = Transform::from_rotate(turn)
                    .post_scale(1.0, 0.55 + 0.45 * sway.abs())
                    .post_translate(px + sway * unit * 0.05, py);
                if let Some(path) = path.finish() {
                    pm.fill_path(&path, &paint, FillRule::Winding, place, None);
                }
            }
        }
    }
}

fn fill_round(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = r.max(0.0).min(w / 2.0).min(h / 2.0);
    let mut pb = PathBuilder::new();
    if r < 0.5 {
        if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, w, h) {
            pb.push_rect(rect);
        }
    } else {
        // Abgerundetes Rechteck aus Viertelkreisen (Kubik-Näherung).
        let k = 0.552_284_8 * r;
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
    }
    if let Some(p) = pb.finish() {
        pm.fill_path(
            &p,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// Balken in Abschnitten mit Lücken; die ersten leuchten, so weit der Wert reicht.
fn bar_segments(
    pm: &mut Pixmap,
    (x, y, w, h): (f32, f32, f32, f32),
    f: f32,
    vertical: bool,
    fx: &Fx,
    on: Color,
    off: Color,
) {
    let n = fx.segments.clamp(1, 200);
    let len = if vertical { h } else { w };
    let step = len / n as f32;
    let gap = (step * 0.25).clamp(1.0, 8.0).min(step / 2.0);
    let lit = (f * n as f32).round() as u32;
    // Hintergrund durchgehend, darauf die leuchtenden Abschnitte.
    fill_round(pm, x, y, w, h, 0.0, off);
    for k in 0..lit.min(n) {
        // k = 0 ist der Anfang (unten bzw. links, umgekehrt oben bzw. rechts).
        let from_start = step * k as f32;
        let c = on;
        let (sx, sy, sw, sh) = match (vertical, fx.reverse) {
            (true, false) => (x, y + h - from_start - step + gap / 2.0, w, step - gap),
            (true, true) => (x, y + from_start + gap / 2.0, w, step - gap),
            (false, false) => (x + from_start + gap / 2.0, y, step - gap, h),
            (false, true) => (x + w - from_start - step + gap / 2.0, y, step - gap, h),
        };
        fill_round(pm, sx, sy, sw, sh, 0.0, c);
    }
}

/// Kreisbogen; Winkel in Grad, 0 = oben, im Uhrzeigersinn, mit wählbaren Enden.
#[allow(clippy::too_many_arguments)]
fn arc_cap(
    pm: &mut Pixmap,
    cx: f32,
    cy: f32,
    r: f32,
    start: f32,
    sweep: f32,
    width: f32,
    c: Color,
    cap: LineCap,
) {
    if r <= 0.0 || sweep.abs() < 0.1 {
        return;
    }
    let steps = ((sweep.abs() / 3.0).ceil() as usize).max(2);
    let mut pb = PathBuilder::new();
    for s in 0..=steps {
        let a = (start + sweep * s as f32 / steps as f32 - 90.0).to_radians();
        let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
        if s == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    if let Some(p) = pb.finish() {
        let stroke = Stroke {
            width,
            line_cap: cap,
            ..Default::default()
        };
        pm.stroke_path(&p, &paint(c), &stroke, Transform::identity(), None);
    }
}

/// Graustufen-Maske (Glyphe) in Farbe auf die Pixmap mischen (vormultipliziert).
/// Linearer Farbverlauf über ein Rechteck, Richtungen wie GDI+ `LinearGradientMode`.
struct Gradient {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    from: [u8; 4],
    to: [u8; 4],
    dir: u8,
}

impl Gradient {
    fn at(&self, px: i32, py: i32) -> [u8; 4] {
        let u = ((px as f32 + 0.5 - self.x) / self.w).clamp(0.0, 1.0);
        let v = ((py as f32 + 0.5 - self.y) / self.h).clamp(0.0, 1.0);
        let t = match self.dir {
            0 => u,
            1 => v,
            2 => (u + v) / 2.0,
            _ => (1.0 - u + v) / 2.0,
        };
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        [
            mix(self.from[0], self.to[0]),
            mix(self.from[1], self.to[1]),
            mix(self.from[2], self.to[2]),
            mix(self.from[3], self.to[3]),
        ]
    }
}

fn blend_mask(pm: &mut Pixmap, gx: i32, gy: i32, w: usize, h: usize, mask: &[u8], c: [u8; 4]) {
    blend_mask_with(pm, gx, gy, w, h, mask, &|_, _| c);
}

/// Wie [`blend_mask`], Farbe je Pixel.
fn blend_mask_with(
    pm: &mut Pixmap,
    gx: i32,
    gy: i32,
    w: usize,
    h: usize,
    mask: &[u8],
    color_at: &dyn Fn(i32, i32) -> [u8; 4],
) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let data = pm.data_mut();
    for row in 0..h as i32 {
        let y = gy + row;
        if y < 0 || y >= ph {
            continue;
        }
        for col in 0..w as i32 {
            let x = gx + col;
            if x < 0 || x >= pw {
                continue;
            }
            let m = mask[(row as usize) * w + col as usize] as u32;
            if m == 0 {
                continue;
            }
            let c = color_at(x, y);
            let cov = m * c[3] as u32 / 255;
            if cov == 0 {
                continue;
            }
            let i = ((y * pw + x) * 4) as usize;
            let inv = 255 - cov;
            for k in 0..3 {
                let src = c[k] as u32 * cov / 255;
                data[i + k] = (src + data[i + k] as u32 * inv / 255) as u8;
            }
            data[i + 3] = (cov + data[i + 3] as u32 * inv / 255) as u8;
        }
    }
}

/// `src` an ganzzahliger Stelle über `pm` legen (vormultipliziert, „darüber“). Wie
/// `draw_pixmap` ohne Drehung und mit voller Deckkraft, aber ein Vielfaches schneller:
/// deckende Pixel werden kopiert, durchsichtige übersprungen.
fn blit_over(pm: &mut Pixmap, x: i32, y: i32, src: &Pixmap) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let (x0, y0) = (x.max(0), y.max(0));
    let (x1, y1) = ((x + sw).min(pw), (y + sh).min(ph));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let n = (x1 - x0) as usize * 4;
    let sdata = src.data();
    let ddata = pm.data_mut();
    for row in y0..y1 {
        let so = (((row - y) * sw + (x0 - x)) * 4) as usize;
        let d0 = ((row * pw + x0) * 4) as usize;
        let s = &sdata[so..so + n];
        let d = &mut ddata[d0..d0 + n];
        for (sp, dp) in s.as_chunks::<4>().0.iter().zip(d.as_chunks_mut::<4>().0) {
            match sp[3] {
                0 => {}
                255 => dp.copy_from_slice(sp),
                a => {
                    let inv = 255 - a as u32;
                    for k in 0..4 {
                        dp[k] = (sp[k] as u32 + (dp[k] as u32 * inv + 127) / 255).min(255) as u8;
                    }
                }
            }
        }
    }
}

/// Der Bereich mit Inhalt (Deckkraft > 0) als eigenes Bild: (links, oben, Bild).
fn crop_ink(pm: &Pixmap) -> (i32, i32, Option<Pixmap>) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let data = pm.data();
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for y in 0..h {
        let row = &data[y * w * 4..(y + 1) * w * 4];
        let px = row.as_chunks::<4>().0;
        let Some(first) = px.iter().position(|p| p[3] != 0) else {
            continue;
        };
        let last = px.iter().rposition(|p| p[3] != 0).unwrap_or(first);
        x0 = x0.min(first);
        x1 = x1.max(last + 1);
        y0 = y0.min(y);
        y1 = y + 1;
    }
    if x0 >= x1 || y0 >= y1 {
        return (0, 0, None);
    }
    let Some(mut out) = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32) else {
        return (0, 0, None);
    };
    let ow = (x1 - x0) * 4;
    let dst = out.data_mut();
    for (i, y) in (y0..y1).enumerate() {
        let src = &data[(y * w + x0) * 4..(y * w + x0) * 4 + ow];
        dst[i * ow..(i + 1) * ow].copy_from_slice(src);
    }
    (x0 as i32, y0 as i32, Some(out))
}

fn scaled_image(bytes: &[u8], w: u32, h: u32, cover: bool) -> Option<Pixmap> {
    if w == 0 || h == 0 {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    reader.limits(limits);
    let img = reader.decode().ok()?.to_rgba8();
    scale_rgba(&img, w, h, cover)
}

/// Bild auf `w`×`h` bringen (ganz zeigen oder füllen) und als Pixmap liefern.
fn scale_rgba(img: &image::RgbaImage, w: u32, h: u32, cover: bool) -> Option<Pixmap> {
    if w == 0 || h == 0 || img.width() == 0 || img.height() == 0 {
        return None;
    }
    let (iw, ih) = img.dimensions();
    let s = if cover {
        (w as f32 / iw as f32).max(h as f32 / ih as f32)
    } else {
        (w as f32 / iw as f32).min(h as f32 / ih as f32)
    };
    let (tw, th) = (
        ((iw as f32 * s).round() as u32).max(1),
        ((ih as f32 * s).round() as u32).max(1),
    );
    let mut scaled = if (tw, th) == (iw, ih) {
        img.clone()
    } else {
        image::imageops::resize(img, tw, th, image::imageops::FilterType::Triangle)
    };
    if cover {
        let (ox, oy) = ((tw.saturating_sub(w)) / 2, (th.saturating_sub(h)) / 2);
        scaled = image::imageops::crop_imm(&scaled, ox, oy, w.min(tw), h.min(th)).to_image();
    }
    let (sw, sh) = scaled.dimensions();
    let mut pm = Pixmap::new(sw, sh)?;
    for (d, s) in pm
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(scaled.pixels())
    {
        let a = s[3] as u32;
        d[0] = (s[0] as u32 * a / 255) as u8;
        d[1] = (s[1] as u32 * a / 255) as u8;
        d[2] = (s[2] as u32 * a / 255) as u8;
        d[3] = s[3];
    }
    Some(pm)
}

fn to_rgba(pm: Pixmap) -> RgbaImage {
    let (w, h) = (pm.width(), pm.height());
    let mut data = pm.take();
    // Vormultipliziert → gerade Alpha
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(w, h, data).expect("Größe passt")
}

/// Zeiger: Drehung aus dem Sensorwert (`Fx::rotate_from`), 0 ohne Sensor oder Wert.
fn needle_angle(fx: &Fx, values: &Readings, t: &LocalTime) -> f32 {
    if fx.rotate_from.is_empty() || fx.rotate_max <= fx.rotate_min {
        return 0.0;
    }
    let Some(v) = crate::model::clock_needle(&fx.rotate_from, t)
        .or_else(|| values.get(&fx.rotate_from).copied())
        .filter(|v| v.is_finite())
    else {
        return 0.0;
    };
    let t = ((v - fx.rotate_min) / (fx.rotate_max - fx.rotate_min)).clamp(0.0, 1.0);
    t as f32 * fx.rotate_sweep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_image_is_cached_and_follows_edits() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let theme = br##"{"format":"detheme","version":1,"meta":{"name":"t"},"canvas":{"width":64,"height":64,"background":"#000000"},
            "layers":[{"type":"image","rect":{"x":0.25,"y":0.25,"w":0.5,"h":0.5},"src":"assets/a.png",
            "fx":{"rotate":30}}]}"##;
        let files = [
            ("theme.json".to_string(), theme.to_vec()),
            ("assets/a.png".to_string(), png),
        ];
        let pkg = crate::package::Package::from_files(files.into_iter().collect()).unwrap();
        let mut r = Renderer::new(pkg, false);
        let (v, t) = (Readings::new(), crate::clock::now());
        let first = r.render(&v, &t);
        assert_eq!(first.get_pixel(32, 32)[0], 255);
        assert_eq!(first, r.render(&v, &t));
        r.package_mut().theme.layers.clear();
        assert_eq!(r.render(&v, &t).get_pixel(32, 32)[0], 0);
    }

    #[test]
    fn blit_over_matches_draw_pixmap() {
        let mut src = Pixmap::new(5, 3).unwrap();
        // deckend, halb durchsichtig (vormultipliziert), leer
        for (i, p) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v: [u8; 4] = match i % 3 {
                0 => [200, 30, 10, 255],
                1 => [60, 20, 90, 128],
                _ => [0, 0, 0, 0],
            };
            p.copy_from_slice(&v);
        }
        let mut a = Pixmap::new(8, 6).unwrap();
        a.fill(Color::from_rgba8(10, 120, 200, 255));
        let mut b = a.clone();
        blit_over(&mut a, 2, 1, &src);
        b.draw_pixmap(
            2,
            1,
            src.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        for (x, y) in a.data().iter().zip(b.data()) {
            assert!((*x as i32 - *y as i32).abs() <= 1, "{x} gegen {y}");
        }
        // teilweise außerhalb: kein Absturz, nur der sichtbare Teil
        blit_over(&mut a, -3, 4, &src);
        blit_over(&mut a, 7, -2, &src);
        blit_over(&mut a, 100, 100, &src);
    }

    #[test]
    fn crop_ink_keeps_only_painted_area() {
        let mut pm = Pixmap::new(10, 8).unwrap();
        let i = (3 * 10 + 4) * 4;
        pm.data_mut()[i..i + 4].copy_from_slice(&[9, 9, 9, 255]);
        let j = (5 * 10 + 6) * 4;
        pm.data_mut()[j..j + 4].copy_from_slice(&[1, 1, 1, 1]);
        let (x, y, img) = crop_ink(&pm);
        let img = img.unwrap();
        assert_eq!((x, y, img.width(), img.height()), (4, 3, 3, 3));
        assert_eq!(&img.data()[0..4], &[9, 9, 9, 255]);
        assert!(crop_ink(&Pixmap::new(4, 4).unwrap()).2.is_none());
    }

    #[test]
    fn gradient_runs_like_gdi_modes() {
        let g = |dir| Gradient {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0,
            from: [0, 0, 0, 255],
            to: [200, 200, 200, 255],
            dir,
        };
        // waagerecht: links dunkel, rechts hell; senkrecht: oben dunkel, unten hell
        assert!(g(0).at(1, 50)[0] < 10 && g(0).at(98, 50)[0] > 190);
        assert!(g(1).at(50, 1)[0] < 10 && g(1).at(50, 98)[0] > 190);
        // diagonal: links oben dunkel, rechts unten hell; rückwärts: rechts oben dunkel
        assert!(g(2).at(1, 1)[0] < 10 && g(2).at(98, 98)[0] > 190);
        assert!(g(3).at(98, 1)[0] < 10 && g(3).at(1, 98)[0] > 190);
    }

    #[test]
    fn needle_turns_with_its_sensor() {
        let fx = Fx {
            rotate_from: "cpu.load".into(),
            rotate_min: 0.0,
            rotate_max: 100.0,
            rotate_sweep: 250.0,
            ..Default::default()
        };
        let noon = LocalTime {
            year: 2026,
            month: 12,
            day: 23,
            weekday: 3,
            hour: 15,
            minute: 30,
            second: 0,
        };
        let hand = |id: &str, max: f64| Fx {
            rotate_from: id.into(),
            rotate_max: max,
            rotate_sweep: 360.0,
            ..Default::default()
        };
        let none = Readings::new();
        assert_eq!(
            needle_angle(&hand("clock.hour12", 12.0), &none, &noon),
            105.0
        );
        assert_eq!(
            needle_angle(&hand("clock.minute", 60.0), &none, &noon),
            180.0
        );
        let mut v = Readings::new();
        assert_eq!(needle_angle(&fx, &v, &noon), 0.0);
        v.insert("cpu.load".into(), 40.0);
        assert_eq!(needle_angle(&fx, &v, &noon), 100.0);
        // außerhalb des Bereichs: am Anschlag
        v.insert("cpu.load".into(), 150.0);
        assert_eq!(needle_angle(&fx, &v, &noon), 250.0);
        v.insert("cpu.load".into(), f64::NAN);
        assert_eq!(needle_angle(&fx, &v, &noon), 0.0);
        assert_eq!(needle_angle(&Fx::default(), &v, &noon), 0.0);
    }

    #[test]
    fn fast_rotation_matches_image_rotation() {
        let f = image::RgbaImage::from_fn(5, 3, |x, y| {
            image::Rgba([
                x as u8 * 40,
                y as u8 * 70,
                9,
                if x == 4 { 128 } else { 255 },
            ])
        });
        for (rot, want) in [
            (90, image::imageops::rotate90(&f)),
            (270, image::imageops::rotate270(&f)),
        ] {
            let pm = rotated_pixmap(&f, rot).unwrap();
            let slow = scale_rgba(&want, 3, 5, true).unwrap();
            assert_eq!((pm.width(), pm.height()), (3, 5));
            assert_eq!(pm.data(), slow.data(), "Drehung {rot}");
        }
    }
}

#[cfg(test)]
mod eq_tests {
    use super::smooth;

    #[test]
    fn soft_equalizer_glides_instead_of_jumping() {
        let mut shown = [0.0f32; 3];
        smooth(&mut shown, &[1.0; 3], 0.016);
        assert!(shown[1] > 0.1 && shown[1] < 0.4, "{}", shown[1]);
        for _ in 0..60 {
            smooth(&mut shown, &[1.0; 3], 0.016);
        }
        assert!(shown[1] > 0.99);
        smooth(&mut shown, &[0.0; 3], 0.016);
        assert!(shown[1] > 0.9, "fällt träge");
    }
}
