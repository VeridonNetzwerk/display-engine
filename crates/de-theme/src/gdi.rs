// SPDX-License-Identifier: GPL-3.0-or-later
//! Text wie Windows GDI+ `DrawString` an einem Punkt (so zeichnet die TURZX-App).
//!
//! Nur für Text-Ebenen mit `gdi: true`. GDI+ setzt Abstände zwischen den Zeichen etwas anders
//! als `ab_glyph`; mit GDI+ selbst liegt der Text pixelgenau wie in der Hersteller-App. Ohne
//! Windows (oder wenn GDI+ die Schrift nicht findet) zeichnet der normale Weg mit denselben
//! Bezugspunkten.

use crate::model::Align;
use tiny_skia::Pixmap;

/// Zeichnet `text` mit Ankerpunkt `(x, y)`: links oben, oben mittig oder rechts oben am
/// GDI+-Zeilenkasten. `em`: Em-Höhe in Pixeln. `data`: Schriftdatei aus dem Theme (dann wird
/// sie statt einer installierten Schrift benutzt). Gibt `None` zurück, wenn GDI+ nicht zeichnen
/// konnte (dann zeichnet der Aufrufer selbst). Sonst der Kasten, in dem Schrift liegt
/// (Pixel: links, oben, rechts, unten).
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn draw(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    align: Align,
    text: &str,
    family: &str,
    data: Option<&[u8]>,
    bold: bool,
    em: f32,
    col: [u8; 4],
    gradient: Option<([u8; 4], u8)>,
) -> Option<[f32; 4]> {
    use windows::Win32::Graphics::GdiPlus::*;
    use windows::core::PCWSTR;

    if text.is_empty() || em <= 0.0 || !started() {
        return None;
    }
    // Schrift aus dem Theme: über eine eigene Schriftsammlung (nicht installiert).
    let (collection, name): (*mut GpFontCollection, Vec<u16>) = match data {
        Some(d) => match private_font(d) {
            Some((c, n)) => (c as *mut GpFontCollection, n),
            None => return None,
        },
        None if family.starts_with("assets/") => return None,
        None => (
            std::ptr::null_mut(),
            family.encode_utf16().chain(Some(0)).collect(),
        ),
    };
    // Nur den Streifen um die Zeile(n) zeichnen, nicht die ganze Leinwand.
    let lines = text.lines().count().max(1) as f32;
    let (cw, ch) = (pm.width() as i32, pm.height() as i32);
    let y0 = ((y - em).floor() as i32).clamp(0, ch);
    let y1 = ((y + em * (1.6 * lines + 1.0)).ceil() as i32).clamp(0, ch);
    let h = y1 - y0;
    if cw <= 0 || h <= 0 {
        return None;
    }
    let stride = cw * 4;
    let mut buf = vec![0u8; (stride * h) as usize];
    let wtext: Vec<u16> = text.encode_utf16().collect();
    let argb_of =
        |c: [u8; 4]| (c[3] as u32) << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
    let argb = argb_of(col);
    let mut ok = false;
    // SAFETY: Alle GDI+-Objekte werden hier erzeugt und vor dem Verlassen freigegeben; die
    // Bitmap schreibt in `buf`, das länger lebt als sie.
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(cw, h, stride, PARGB32, Some(buf.as_mut_ptr()), &mut bmp)
            != Status(0)
            || bmp.is_null()
        {
            return None;
        }
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        let mut fam: *mut GpFontFamily = std::ptr::null_mut();
        let mut font: *mut GpFont = std::ptr::null_mut();
        let mut brush: *mut GpBrush = std::ptr::null_mut();
        let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == Status(0)
            && GdipCreateFontFamilyFromName(PCWSTR(name.as_ptr()), collection, &mut fam)
                == Status(0)
            && {
                // Gewünschter Schnitt; eine Datei aus dem Theme hat oft nur einen.
                let want = if bold {
                    FontStyleBold.0
                } else {
                    FontStyleRegular.0
                };
                let styles = [want, FontStyleRegular.0, FontStyleBold.0];
                styles.iter().any(|s| {
                    let mut avail = windows::core::BOOL(0);
                    (collection.is_null()
                        || (GdipIsStyleAvailable(fam, *s, &mut avail) == Status(0)
                            && avail.as_bool()))
                        && GdipCreateFont(fam, em, *s, UnitPixel, &mut font) == Status(0)
                })
            }
            && GdipCreateStringFormat(0, 0, &mut fmt) == Status(0)
        {
            let a = match align {
                Align::Left => StringAlignmentNear,
                Align::Center => StringAlignmentCenter,
                Align::Right => StringAlignmentFar,
            };
            GdipSetStringFormatAlign(fmt, a);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAlias);
            let rect = RectF {
                X: x,
                Y: y - y0 as f32,
                Width: 0.0,
                Height: 0.0,
            };
            // Farbverlauf über den Textkasten, den GDI+ misst (so wie die TURZX-App;
            // nachgemessen am Vorschaubild eines ROG-Themes).
            let mut made = false;
            if let Some((c2, dir)) = gradient {
                let mut bb = RectF::default();
                if GdipMeasureString(
                    g,
                    PCWSTR(wtext.as_ptr()),
                    wtext.len() as i32,
                    font,
                    &rect,
                    fmt,
                    &mut bb,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == Status(0)
                    && bb.Width > 0.0
                    && bb.Height > 0.0
                {
                    let mode = LinearGradientMode(dir.min(3) as i32);
                    let mut lb: *mut GpLineGradient = std::ptr::null_mut();
                    if GdipCreateLineBrushFromRect(
                        &bb,
                        argb,
                        argb_of(c2),
                        mode,
                        WrapModeTile,
                        &mut lb,
                    ) == Status(0)
                    {
                        brush = lb as *mut GpBrush;
                        made = true;
                    }
                }
            }
            if !made {
                let mut sf: *mut GpSolidFill = std::ptr::null_mut();
                if GdipCreateSolidFill(argb, &mut sf) == Status(0) {
                    brush = sf as *mut GpBrush;
                }
            }
            ok = !brush.is_null()
                && GdipDrawString(
                    g,
                    PCWSTR(wtext.as_ptr()),
                    wtext.len() as i32,
                    font,
                    &rect,
                    fmt,
                    brush as *const GpBrush,
                ) == Status(0);
        }
        if !fmt.is_null() {
            GdipDeleteStringFormat(fmt);
        }
        if !brush.is_null() {
            GdipDeleteBrush(brush);
        }
        if !font.is_null() {
            GdipDeleteFont(font);
        }
        if !fam.is_null() {
            GdipDeleteFontFamily(fam);
        }
        if !g.is_null() {
            GdipDeleteGraphics(g);
        }
        GdipDisposeImage(bmp as *mut GpImage);
    }
    if !ok {
        return None;
    }
    // Wo tatsächlich Schrift liegt (für den Auswahlrahmen im Editor).
    let (mut x0, mut y0b, mut x1, mut y1b) = (i32::MAX, i32::MAX, -1, -1);
    // Vormultipliziertes BGRA über das (ebenfalls vormultiplizierte) RGBA der Leinwand legen.
    let data = pm.data_mut();
    for row in 0..h {
        let src = &buf[(row * stride) as usize..((row + 1) * stride) as usize];
        let off = ((y0 + row) * stride) as usize;
        let dst = &mut data[off..off + stride as usize];
        for (s, d) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<4>().0.iter_mut())
        {
            let sa = s[3] as u32;
            if sa == 0 {
                continue;
            }
            if sa > 8 {
                let px = (s.as_ptr() as usize - src.as_ptr() as usize) as i32 / 4;
                x0 = x0.min(px);
                x1 = x1.max(px);
                y0b = y0b.min(row);
                y1b = y1b.max(row);
            }
            let inv = 255 - sa;
            let over = |sv: u8, dv: u8| (sv as u32 + (dv as u32 * inv + 127) / 255).min(255) as u8;
            d[0] = over(s[2], d[0]);
            d[1] = over(s[1], d[1]);
            d[2] = over(s[0], d[2]);
            d[3] = over(s[3], d[3]);
        }
    }
    if x1 < 0 {
        // nichts Sichtbares (z. B. nur Leerzeichen): gezeichnet, aber ohne Kasten
        return Some([x, y, x, y]);
    }
    Some([
        x0 as f32,
        (y0 + y0b) as f32,
        (x1 + 1) as f32,
        (y0 + y1b + 1) as f32,
    ])
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
pub fn draw(
    _pm: &mut Pixmap,
    _x: f32,
    _y: f32,
    _align: Align,
    _text: &str,
    _family: &str,
    _data: Option<&[u8]>,
    _bold: bool,
    _em: f32,
    _col: [u8; 4],
    _gradient: Option<([u8; 4], u8)>,
) -> Option<[f32; 4]> {
    None
}

/// Schriftdatei aus dem Theme als GDI+-Schriftsammlung: (Sammlung, Familienname mit 0 am Ende).
/// Je Datei einmal angelegt und für die Laufzeit behalten (die Daten auch, GDI+ liest daraus).
/// Höchstens 64 verschiedene Dateien.
#[cfg(windows)]
fn private_font(data: &[u8]) -> Option<(usize, Vec<u16>)> {
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    use std::sync::Mutex;
    use windows::Win32::Graphics::GdiPlus::*;
    type Cache = HashMap<u64, Option<(usize, Vec<u16>)>>;
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    let key = h.finish();
    let mut guard = CACHE.lock().ok()?;
    let cache = guard.get_or_insert_with(HashMap::new);
    if let Some(v) = cache.get(&key) {
        return v.clone();
    }
    if cache.len() >= 64 || data.is_empty() || data.len() > i32::MAX as usize {
        return None;
    }
    let bytes: &'static [u8] = Box::leak(data.to_vec().into_boxed_slice());
    // SAFETY: `bytes` lebt bis zum Prozessende; die Sammlung wird nie freigegeben (sie steht
    // im Cache). Die Familien aus der Liste gehören der Sammlung und werden nur gelesen.
    let found = unsafe {
        let mut c: *mut GpFontCollection = std::ptr::null_mut();
        let mut out = None;
        if GdipNewPrivateFontCollection(&mut c) == Status(0)
            && !c.is_null()
            && GdipPrivateAddMemoryFont(c, bytes.as_ptr().cast(), bytes.len() as i32) == Status(0)
        {
            let mut fams = [std::ptr::null_mut::<GpFontFamily>(); 1];
            let mut n = 0i32;
            let mut name = [0u16; 32];
            if GdipGetFontCollectionFamilyList(c, &mut fams, &mut n) == Status(0)
                && n > 0
                && GdipGetFamilyName(fams[0], &mut name, 0) == Status(0)
            {
                let end = name.iter().position(|&u| u == 0).unwrap_or(31);
                let mut v = name[..end].to_vec();
                v.push(0);
                out = Some((c as usize, v));
            }
        }
        out
    };
    cache.insert(key, found.clone());
    found
}

/// `PixelFormat32bppPARGB` aus GdiPlusPixelFormats.h.
#[cfg(windows)]
const PARGB32: i32 = 0x000E_200B;

/// GDI+ einmal je Prozess starten.
#[cfg(windows)]
fn started() -> bool {
    use windows::Win32::Graphics::GdiPlus::*;
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0usize;
        // SAFETY: Eingabe ist gültig; die Ausgabe wird ohne Hintergrund-Thread-Option nicht gebraucht.
        unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == Status(0) }
    })
}
