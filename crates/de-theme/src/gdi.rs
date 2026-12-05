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
/// GDI+-Zeilenkasten. `em`: Em-Höhe in Pixeln. Gibt `false` zurück, wenn GDI+ nicht zeichnen
/// konnte (dann zeichnet der Aufrufer selbst).
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn draw(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    align: Align,
    text: &str,
    family: &str,
    bold: bool,
    em: f32,
    col: [u8; 4],
) -> bool {
    use windows::Win32::Graphics::GdiPlus::*;
    use windows::core::PCWSTR;

    if family.starts_with("assets/") || text.is_empty() || em <= 0.0 || !started() {
        return false;
    }
    // Nur den Streifen um die Zeile(n) zeichnen, nicht die ganze Leinwand.
    let lines = text.lines().count().max(1) as f32;
    let (cw, ch) = (pm.width() as i32, pm.height() as i32);
    let y0 = ((y - em).floor() as i32).clamp(0, ch);
    let y1 = ((y + em * (1.6 * lines + 1.0)).ceil() as i32).clamp(0, ch);
    let h = y1 - y0;
    if cw <= 0 || h <= 0 {
        return false;
    }
    let stride = cw * 4;
    let mut buf = vec![0u8; (stride * h) as usize];
    let name: Vec<u16> = family.encode_utf16().chain(Some(0)).collect();
    let wtext: Vec<u16> = text.encode_utf16().collect();
    let argb = (col[3] as u32) << 24 | (col[0] as u32) << 16 | (col[1] as u32) << 8 | col[2] as u32;
    let mut ok = false;
    // SAFETY: Alle GDI+-Objekte werden hier erzeugt und vor dem Verlassen freigegeben; die
    // Bitmap schreibt in `buf`, das länger lebt als sie.
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(cw, h, stride, PARGB32, Some(buf.as_mut_ptr()), &mut bmp)
            != Status(0)
            || bmp.is_null()
        {
            return false;
        }
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        let mut fam: *mut GpFontFamily = std::ptr::null_mut();
        let mut font: *mut GpFont = std::ptr::null_mut();
        let mut brush: *mut GpSolidFill = std::ptr::null_mut();
        let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == Status(0)
            && GdipCreateFontFamilyFromName(PCWSTR(name.as_ptr()), std::ptr::null_mut(), &mut fam)
                == Status(0)
            && GdipCreateFont(
                fam,
                em,
                if bold {
                    FontStyleBold.0
                } else {
                    FontStyleRegular.0
                },
                UnitPixel,
                &mut font,
            ) == Status(0)
            && GdipCreateSolidFill(argb, &mut brush) == Status(0)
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
            ok = GdipDrawString(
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
            GdipDeleteBrush(brush as *mut GpBrush);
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
        return false;
    }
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
            let inv = 255 - sa;
            let over = |sv: u8, dv: u8| (sv as u32 + (dv as u32 * inv + 127) / 255).min(255) as u8;
            d[0] = over(s[2], d[0]);
            d[1] = over(s[1], d[1]);
            d[2] = over(s[0], d[2]);
            d[3] = over(s[3], d[3]);
        }
    }
    true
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
    _bold: bool,
    _em: f32,
    _col: [u8; 4],
) -> bool {
    false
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
