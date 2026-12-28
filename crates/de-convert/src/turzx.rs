// SPDX-License-Identifier: GPL-3.0-or-later
//! TURZX themes: `.turtheme` (current TURZX app) and `.data` (old 3.5″ themes).
//!
//! Both are NRBF files. They are read with the project's own reader from [`crate::nrbf`]; only
//! expected classes are accepted. Paths from the theme author's PC, old measured values and the
//! preview image are not carried over.

use crate::colors;
use crate::common::{Builder, range_of, value_format};
use crate::nrbf::{self, Graph, Object, Value};
use crate::{ConvertError, Imported};
use de_theme::model::{Align, ClockFormat, Layer, Rect, ValueFormat};

/// Classes that may occur in TURZX files. `ns` is the namespace of the root.
fn allowed(class: &str, ns: &str) -> bool {
    let generic = |prefix: &str| class.starts_with(prefix);
    (class.starts_with(ns) && class[ns.len()..].starts_with('.'))
        || generic("System.Drawing.")
        || generic("System.Collections.Generic.List`1")
        || generic("System.Collections.Generic.Queue`1")
        || generic("System.Collections.ObjectModel.ObservableCollection`1")
}

fn check_classes(g: &Graph, root_class: &str) -> Result<(), ConvertError> {
    let ns = root_class.rsplit_once('.').map(|(n, _)| n).unwrap_or("");
    if ns.is_empty() {
        return Err(ConvertError::UnknownClass(root_class.into()));
    }
    for c in g.classes() {
        if !allowed(c, ns) {
            return Err(ConvertError::UnknownClass(c.into()));
        }
    }
    Ok(())
}

/// Color according to the rules of `System.Drawing.Color` (`state`).
/// `None`: not set (Color.Empty). Second value: system color replaced.
fn color(g: &Graph, o: &Object, name: &str) -> Option<([u8; 4], bool)> {
    let c = g.obj(o, name)?;
    let state = g.int(c, "state").unwrap_or(0);
    let value = g.int(c, "value").unwrap_or(0);
    let known = g.int(c, "knownColor").unwrap_or(0);
    let argb = |v: i64| {
        let v = v as u32;
        [(v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8]
    };
    if state & 2 != 0 {
        return Some((argb(value), false));
    }
    if state & 1 != 0 {
        return colors::known(known).map(|c| (c, colors::is_system(known)));
    }
    if state & 8 != 0 {
        let n = g.str(c, "name")?;
        return colors::named(n).map(|[r, gg, b]| ([r, gg, b, 255], false));
    }
    // Old files (.data) do not always set `state`: then value counts, otherwise knownColor.
    if value != 0 {
        return Some((argb(value), false));
    }
    if known > 0 {
        return colors::known(known).map(|c| (c, colors::is_system(known)));
    }
    None
}

fn color_or(
    g: &Graph,
    o: &Object,
    name: &str,
    default: [u8; 4],
    why: &mut Vec<(String, String)>,
) -> [u8; 4] {
    match color(g, o, name) {
        Some((c, system)) => {
            if system {
                why.push((
                    "Windows-Systemfarbe durch Grau ersetzt".into(),
                    "Windows system colour replaced by grey".into(),
                ));
            }
            c
        }
        None => default,
    }
}

// ---------------------------------------------------------------------------- Sensors

/// What is taken from a TURZX data source.
enum Bind {
    Sensor(&'static str, Option<(&'static str, &'static str)>),
    Clock(ClockFormat, Option<(&'static str, &'static str)>),
    Lost(&'static str, &'static str),
}

const NO_SENSOR: (&str, &str) = (
    "diesen Messwert gibt es in Display Engine nicht",
    "Display Engine has no such sensor",
);
const UNIT_DIFF: (&str, &str) = (
    "eigene Einheit und Rundung statt der des Originals",
    "own unit and rounding instead of the original's",
);

const DRIVE_TEMPS: [&str; 8] = [
    "drive.0.temp",
    "drive.1.temp",
    "drive.2.temp",
    "drive.3.temp",
    "drive.4.temp",
    "drive.5.temp",
    "drive.6.temp",
    "drive.7.temp",
];

/// Names of this PC as text (`{cpu.name}` etc. is set by the renderer). Second value: spelling
/// differs from the original.
fn system_text_token(name: &str) -> Option<(&'static str, bool)> {
    match name {
        "CPUMODEL" => Some(("{cpu.name}", false)),
        "GPUMODEL" => Some(("{gpu.name}", true)),
        "RAMMODEL" => Some(("{mem.name}", true)),
        // "Sunny to cloudy 20° northeast wind" in the original; here weather from Open-Meteo.
        "Weather" | "WEATHER" => Some(("{weather.text}", true)),
        _ => None,
    }
}

const BOARD_FAN_GUESS: (&str, &str) = (
    "Anschluss am Mainboard angenommen (im Editor änderbar); nur Nuvoton NCT6798D",
    "board header assumed (changeable in the editor); Nuvoton NCT6798D only",
);

/// `.turtheme`: data name (+ sub name) according to the TURZX data list.
fn bind_turtheme(name: &str, sub: &str) -> Bind {
    use Bind::*;
    match name {
        "CPULOAD" => Sensor("cpu.load", None),
        "CPUCLOCK" => Sensor("cpu.clock", None),
        "CPUCLOCK_G" => Sensor("cpu.clock", Some(UNIT_DIFF)),
        "GPULOAD" => Sensor("gpu.load", None),
        "GPUTEMP" => Sensor("gpu.temp", None),
        "GPUCLOCK" => Sensor("gpu.clock", None),
        "GPUCLOCK_G" => Sensor("gpu.clock", Some(UNIT_DIFF)),
        "GPURAM" => Sensor("gpu.vram.used", Some(UNIT_DIFF)),
        "GPURAMLOAD" => Sensor("gpu.vram.load", None),
        "GPURAMTOTAL" => Sensor("gpu.vram.total", Some(UNIT_DIFF)),
        "GPUPWR" => Sensor("gpu.power", None),
        "GPUFAN" => Sensor("gpu.fan.rpm", None),
        "CPUFAN" => Sensor(
            "cpu.fan",
            Some((
                "Mainboard-Lüfter 2 (bei ASUS der CPU-Anschluss); nur Nuvoton NCT6798D",
                "board fan 2 (the CPU header on ASUS); Nuvoton NCT6798D only",
            )),
        ),
        // Which connector on the motherboard this is is not in the file: assumed as with ASUS with
        // NCT6798D (1 = chassis 1, 2 = CPU, 3 = chassis 2, 4 = chassis 3, 6 = pump). In the editor
        // the fan can be reassigned.
        "CASEFAN1" => Sensor("board.fan.1", Some(BOARD_FAN_GUESS)),
        "CASEFAN2" => Sensor("board.fan.3", Some(BOARD_FAN_GUESS)),
        "CASEFAN3" => Sensor("board.fan.4", Some(BOARD_FAN_GUESS)),
        "WATERPUMP" => Sensor("board.fan.6", Some(BOARD_FAN_GUESS)),
        "APM" => Sensor(
            "input.apm",
            Some((
                "als Tasten und Mausklicks pro Minute gedeutet",
                "read as key presses and mouse clicks per minute",
            )),
        ),
        "CPUVOLTAGE" => Sensor(
            "cpu.voltage",
            Some(("nur AMD Ryzen bis Zen 3", "AMD Ryzen up to Zen 3 only")),
        ),
        "GPUVOLTAGE" => Sensor(
            "gpu.voltage",
            Some(("nur NVIDIA (NvAPI)", "NVIDIA only (NvAPI)")),
        ),
        "RAMLOAD" => Sensor("mem.load", None),
        "RAM" | "RAM_GB" => Sensor("mem.used", Some(UNIT_DIFF)),
        "RAMTOTAL" | "RAMTOTAL_GB" => Sensor("mem.total", Some(UNIT_DIFF)),
        // Whole KB/s as in all example values of the TURZX themes ("888KB/s").
        "UPSPEED" => Sensor("net.up", None),
        "DOWNDSPEED" => Sensor("net.down", None),
        "RAMVALID" => Sensor(
            "mem.free",
            Some(("als freier Arbeitsspeicher gedeutet", "read as free memory")),
        ),
        "Volume" => Sensor("audio.volume", None),
        "HDDTEMP" => match sub.trim().parse::<usize>() {
            Ok(n) if n < DRIVE_TEMPS.len() => Sensor(
                DRIVE_TEMPS[n],
                Some((
                    "Laufwerksnummer wie in Windows angenommen",
                    "drive number as in Windows assumed",
                )),
            ),
            _ => Lost(NO_SENSOR.0, NO_SENSOR.1),
        },
        // Usage of a drive; the number does not say which letter is meant.
        "HDDUSED" => match sub.trim() {
            d if d.len() == 1 && d.chars().all(|c| c.is_ascii_alphabetic()) => Sensor(
                drive_load(d),
                Some(("als belegt in % gedeutet", "read as used in %")),
            ),
            _ => Sensor(
                "disk.C.load",
                Some((
                    "Laufwerk C:, belegt in %, angenommen",
                    "drive C:, used in %, assumed",
                )),
            ),
        },
        "RAMVALID_GB" => Sensor(
            "mem.free",
            Some(("als freier Arbeitsspeicher gedeutet", "read as free memory")),
        ),
        "DRVLOAD" => match sub.trim() {
            d if d.len() == 1 && d.chars().all(|c| c.is_ascii_alphabetic()) => {
                Sensor(drive_load(d), None)
            }
            _ => Sensor(
                "disk.C.load",
                Some(("Laufwerk C: angenommen", "drive C: assumed")),
            ),
        },
        "TIME" => match sub {
            "h:m:s" => Clock(ClockFormat::TimeSeconds, None),
            "h:m" | "hm" | "HHmm" | "" => Clock(ClockFormat::Time, None),
            // Individual parts: hour (12/24), minute, second. The colon is a separate text.
            "h" | "H" | "HH" | "h_24" => Clock(ClockFormat::Hour, None),
            "h_12" | "hh" => Clock(ClockFormat::Hour12, None),
            "m" | "mm" => Clock(ClockFormat::Minute, None),
            "s" | "ss" => Clock(ClockFormat::Second, None),
            _ => Clock(
                ClockFormat::Time,
                Some((
                    "nur Teil der Uhrzeit im Original; hier ganze Uhrzeit",
                    "original shows part of the time; full time here",
                )),
            ),
        },
        "DATE" => match sub {
            "Y-M-D" | "yyyy-MM-dd" => Clock(ClockFormat::DateIso, None),
            "Y" | "y" | "yyyy" => Clock(ClockFormat::Year, None),
            "M" | "MM" => Clock(ClockFormat::Month, None),
            "D" | "d" | "dd" => Clock(ClockFormat::Day, None),
            "" => Clock(
                ClockFormat::DateShort,
                Some((
                    "Datum im Format der Sprache",
                    "date in the language's format",
                )),
            ),
            _ => Clock(
                ClockFormat::DateShort,
                Some((
                    "nur Teil des Datums im Original; hier ganzes Datum",
                    "original shows part of the date; full date here",
                )),
            ),
        },
        "DAY" => match sub {
            "Day_en" => Clock(ClockFormat::WeekdayShortEn, None),
            _ => Clock(
                ClockFormat::Weekday,
                Some(("Wochentag ausgeschrieben", "weekday spelled out")),
            ),
        },
        "CPUTEMP" => Sensor("cpu.temp", None),
        "CPUPWR" => Sensor("cpu.power", None),
        "FPS" => Sensor(
            "game.fps",
            Some((
                "Bilder/s des Programms im Vordergrund",
                "frames/s of the foreground program",
            )),
        ),
        _ => Lost(NO_SENSOR.0, NO_SENSOR.1),
    }
}

/// Number format and unit symbols as in the TURZX app (`ShowUnit` appends it). Third value `false`:
/// original writes differently (e.g. two decimal places).
fn turtheme_format(name: &str, sensor: &str) -> (ValueFormat, &'static str, bool) {
    match name {
        "CPUCLOCK" | "GPUCLOCK" => (ValueFormat::Value, "M", true),
        "CPUCLOCK_G" | "GPUCLOCK_G" => (ValueFormat::Ghz, "G", false),
        "GPURAM" | "GPURAMTOTAL" | "RAM" | "RAMTOTAL" => (ValueFormat::Mb, "M", true),
        "RAM_GB" | "RAMTOTAL_GB" => (ValueFormat::Gb, "G", true),
        "UPSPEED" | "DOWNDSPEED" => (ValueFormat::KbS, "KB/s", true),
        "RAMVALID" => (ValueFormat::Mb, "M", true),
        "RAMVALID_GB" => (ValueFormat::Gb, "G", true),
        "HDDTEMP" | "CPUTEMP" => (ValueFormat::Value, "°", true),
        "GPUFAN" | "CPUFAN" => (ValueFormat::Value, "R", true),
        "CPUVOLTAGE" | "GPUVOLTAGE" => (ValueFormat::Value2, "V", false),
        "GPUPWR" | "CPUPWR" => (ValueFormat::Value, "W", true),
        "FPS" => (ValueFormat::Value, "FPS", true),
        "GPUTEMP" => (ValueFormat::Value, "°", true),
        _ => match de_sensors::unit_of(sensor) {
            Some(de_sensors::Unit::Percent) => (ValueFormat::Value, "%", true),
            _ => (ValueFormat::Value, "", false),
        },
    }
}

fn drive_load(d: &str) -> &'static str {
    const L: [&str; 26] = [
        "disk.A.load",
        "disk.B.load",
        "disk.C.load",
        "disk.D.load",
        "disk.E.load",
        "disk.F.load",
        "disk.G.load",
        "disk.H.load",
        "disk.I.load",
        "disk.J.load",
        "disk.K.load",
        "disk.L.load",
        "disk.M.load",
        "disk.N.load",
        "disk.O.load",
        "disk.P.load",
        "disk.Q.load",
        "disk.R.load",
        "disk.S.load",
        "disk.T.load",
        "disk.U.load",
        "disk.V.load",
        "disk.W.load",
        "disk.X.load",
        "disk.Y.load",
        "disk.Z.load",
    ];
    let c = d.to_ascii_uppercase().as_bytes()[0];
    L[(c - b'A') as usize]
}

/// `.data`: entry names of the old 3.5″ themes.
fn bind_data(name: &str) -> Bind {
    use Bind::*;
    match name {
        "CpuLoad" => Sensor("cpu.load", None),
        "CpuFreq" => Sensor("cpu.clock", None),
        "GpuLoad" => Sensor("gpu.load", None),
        "GpuTemp" => Sensor("gpu.temp", None),
        "GpuFan" => Sensor("gpu.fan.rpm", None),
        "GpuRam" => Sensor("gpu.vram.used", None),
        "RamLoad" => Sensor("mem.load", None),
        "RamValue" => Sensor("mem.used", None),
        "HDDLoad" => Sensor(
            "disk.C.load",
            Some(("Laufwerk C: angenommen", "drive C: assumed")),
        ),
        "InternetUp" => Sensor(
            "net.up",
            Some(("Summe aller Netzwerkkarten", "sum of all network adapters")),
        ),
        "InternetDown" => Sensor(
            "net.down",
            Some(("Summe aller Netzwerkkarten", "sum of all network adapters")),
        ),
        "Time" => Clock(ClockFormat::Time, None),
        "Date" => Clock(
            ClockFormat::DateShort,
            Some((
                "Datum im Format der Sprache",
                "date in the language's format",
            )),
        ),
        "CpuTemp" => Sensor("cpu.temp", None),
        "CpuFan" => bind_turtheme("CPUFAN", ""),
        "CpuPower" => Sensor("cpu.power", None),
        "HDDTemp" => Sensor(
            "drive.0.temp",
            Some((
                "erstes Laufwerk (Nummer 0 in Windows) angenommen",
                "first drive (number 0 in Windows) assumed",
            )),
        ),
        // Written this way in the files of the manufacturer app.
        "VulomeLoad" | "Volume" => Sensor("audio.volume", None),
        "GpuRamLoad" => Sensor("gpu.vram.load", None),
        _ => Lost(NO_SENSOR.0, NO_SENSOR.1),
    }
}

fn reason(r: Option<(&str, &str)>, why: &mut Vec<(String, String)>) {
    if let Some((de, en)) = r {
        why.push((de.into(), en.into()));
    }
}

// ---------------------------------------------------------------------------- .turtheme

/// Searches for the background video of a `.turtheme`. The file names paths on the PC on which the
/// theme was saved (`videoPath` etc.), plus the name on the display (`videoTargetPath`). Only video
/// files (MP4, M4V, MOV, WMV, AVI, MKV) with these names are searched for,
/// - next to the theme file,
/// - in the folders mentioned, but only on local drives (no network paths),
/// - in the folder `video\<size>` of the manufacturer app, if the theme file is in `theme\<size>`.
///
/// Raw `.h264` streams of the manufacturer app cannot be played and do not count.
pub fn find_video(names: &[&str], theme_file: &std::path::Path) -> Option<std::path::PathBuf> {
    use std::path::{Path, PathBuf};
    let base = |s: &str| -> String { s.rsplit(['/', '\\']).next().unwrap_or(s).to_string() };
    // Local, absolute folder without ".." (e.g. `C:\TURZX\video\4801920`).
    let local_dir = |s: &str| -> Option<PathBuf> {
        let s = s.replace('/', "\\");
        let (dir, _) = s.rsplit_once('\\')?;
        let b = dir.as_bytes();
        let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
        if !drive || dir.split('\\').any(|c| c == "..") {
            return None;
        }
        Some(PathBuf::from(dir))
    };
    let mut files: Vec<String> = Vec::new();
    for n in names {
        let f = base(n);
        // Manufacturer raw file `X.mp4.h264` → `X.mp4`
        let f = f.strip_suffix(".h264").map(str::to_string).unwrap_or(f);
        if de_theme::package::is_video_name(&f) && !files.contains(&f) {
            files.push(f);
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    let add = |d: PathBuf, dirs: &mut Vec<PathBuf>| {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    };
    if let Some(d) = theme_file.parent() {
        add(d.to_path_buf(), &mut dirs);
        // …\theme\4801920\x.turtheme → …\video\4801920
        if let (Some(size), Some(theme_dir)) = (d.file_name(), d.parent())
            && theme_dir
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("theme"))
            && let Some(app) = theme_dir.parent()
        {
            add(app.join("video").join(size), &mut dirs);
        }
        // Shared folder: package\theme\x.turtheme next to package\video\x.mp4
        for base in [Some(d), d.parent()].into_iter().flatten() {
            for sub in ["video", "videos"] {
                add(base.join(sub), &mut dirs);
            }
        }
    }
    for n in names {
        if let Some(d) = local_dir(n) {
            add(d, &mut dirs);
        }
    }
    let ok = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0);
    for d in &dirs {
        for f in &files {
            let p = d.join(f);
            if ok(&p) {
                return Some(p);
            }
        }
    }
    // Renamed: if exactly one video lies next to the theme, it is the one being looked for (`_180`
    // is the version rotated by 180° from the manufacturer app).
    let near = theme_file.parent()?;
    let mut near_dirs = vec![near.to_path_buf(), near.join("video")];
    if near
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("theme"))
        && let Some(pack) = near.parent()
    {
        near_dirs.push(pack.join("video"));
    }
    for d in near_dirs {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().map(|n| n.to_string_lossy().to_string());
                n.is_some_and(|n| {
                    de_theme::package::is_video_name(&n) && !n.to_lowercase().contains("_180.")
                }) && ok(p)
            })
            .collect();
        if found.len() == 1 {
            return found.pop();
        }
    }
    None
}

pub fn import_turtheme(bytes: &[u8], file_stem: &str) -> Result<Imported, ConvertError> {
    import_turtheme_at(bytes, file_stem, None)
}

/// As [`import_turtheme`]. The file path is additionally used to look for the background video and
/// pack it into the theme (see [`find_video`]).
pub fn import_turtheme_at(
    bytes: &[u8],
    file_stem: &str,
    path: Option<&std::path::Path>,
) -> Result<Imported, ConvertError> {
    import_turtheme_full(bytes, file_stem, path, None)
}

/// As [`import_turtheme_at`], with a background video of your own choosing (instead of searching
/// for it).
pub fn import_turtheme_full(
    bytes: &[u8],
    file_stem: &str,
    path: Option<&std::path::Path>,
    chosen_video: Option<&std::path::Path>,
) -> Result<Imported, ConvertError> {
    let g = nrbf::parse(bytes)?;
    let root = g.root().ok_or(ConvertError::NotTheme)?;
    if !root.class.ends_with(".Theme") {
        return Err(ConvertError::NotTheme);
    }
    check_classes(&g, &root.class)?;

    let w = g.int(root, "width").unwrap_or(0);
    let h = g.int(root, "height").unwrap_or(0);
    if !(16..=4096).contains(&w) || !(16..=4096).contains(&h) {
        return Err(ConvertError::Canvas(w, h));
    }
    let name = g
        .str(root, "name")
        .filter(|n| !n.trim().is_empty())
        .unwrap_or(file_stem)
        .to_string();
    let mut b = Builder::new(w as u32, h as u32, &name);
    b.pkg.theme.meta.tags = vec!["turzx".into()];
    // Fonts that are not installed often lie in the folder of the manufacturer app.
    if let Some(app) = path.and_then(crate::vendor::app_dir) {
        b.font_dirs.push(app.join("fonts"));
    }
    b.report.note(
        "Pfade vom PC des Theme-Autors, alte Messwerte und das gespeicherte Vorschaubild wurden nicht übernommen.",
        "Paths from the theme author's PC, old readings and the stored preview were not imported.",
    );
    b.report.note(
        "Texte können um wenige Pixel anders sitzen, weil Windows-GDI+ Schrift etwas anders setzt.",
        "Text may sit a few pixels off because Windows GDI+ lays out text slightly differently.",
    );

    let mut video: Option<(String, Option<(u32, u32)>)> = None;
    let names: Vec<&str> = ["videoTargetPath", "videoName", "o_videoPath", "videoPath"]
        .iter()
        .filter_map(|k| g.str(root, k))
        .filter(|v| !v.trim().is_empty())
        .collect();
    if !names.is_empty() || chosen_video.is_some() {
        let found = match chosen_video {
            Some(v) => Some(v.to_path_buf()),
            None => path.and_then(|p| find_video(&names, p)),
        };
        match found {
            Some(found) => match std::fs::read(&found) {
                Ok(bytes) if bytes.len() as u64 <= de_theme::package::MAX_FILE_BYTES => {
                    let size = crate::vendor::mp4_size(&bytes);
                    let file = found
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "video.mp4".into());
                    if let Ok(src) = de_theme::edit::import_asset(&mut b.pkg, &file, bytes) {
                        let (de, en) = if chosen_video.is_some() {
                            (
                                format!("Video „{file}“ selbst ausgewählt und eingepackt"),
                                format!("video \"{file}\" chosen by you and packed"),
                            )
                        } else {
                            (
                                format!("Video „{file}“ aus dem Ordner der Hersteller-App eingepackt"),
                                format!("video \"{file}\" packed from the vendor app's folder"),
                            )
                        };
                        b.report.push(
                            "Hintergrundvideo",
                            crate::report::Status::Taken,
                            &de,
                            &en,
                        );
                        video = Some((src, size));
                    }
                }
                Ok(_) => b.report.lost(
                    "Hintergrundvideo",
                    "Video größer als 32 MB; als Standbild übernommen",
                    "video larger than 32 MB; imported as a still",
                ),
                Err(_) => b.report.lost(
                    "Hintergrundvideo",
                    "Video ließ sich nicht lesen; als Standbild übernommen",
                    "the video could not be read; imported as a still",
                ),
            },
            None => b.report.lost(
                "Hintergrundvideo",
                "Video nicht gefunden (weder neben der Theme-Datei noch im Ordner der Hersteller-App) oder nur als .h264; als Standbild übernommen",
                "video not found (neither next to the theme file nor in the vendor app's folder) or only as .h264; imported as a still",
            ),
        }
    }

    let list = g
        .obj(root, "GraphList")
        .map(|l| g.list(l))
        .unwrap_or_default();
    for (i, item) in list.iter().enumerate() {
        turtheme_item(&g, &mut b, i, item, &mut video);
    }
    // No element has taken over the video: as the bottom layer across the whole surface.
    if let Some((src, size)) = video {
        let target = (b.w, b.h);
        let rotate = turn_video(&mut b, size, target);
        b.pkg.theme.layers.insert(
            0,
            Layer::Video {
                rect: de_theme::model::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                },
                src,
                cover: true,
                poster: None,
                crop: None,
                rotate,
            }
            .into(),
        );
    }
    let (pkg, report) = b.finish();
    Ok(Imported {
        package: pkg,
        report,
        format: crate::Format::Turtheme,
    })
}

/// Rotation for the background video, so that it runs in the same orientation as the theme.
/// Reported in the report when it is rotated.
fn turn_video(b: &mut Builder, size: Option<(u32, u32)>, target: (f32, f32)) -> u16 {
    let rotate = size.map_or(0, |s| crate::vendor::video_rotation(s, target));
    if rotate != 0 {
        b.report.note(
            "Das Video liegt hochkant gespeichert vor und wird für dieses Theme gedreht.",
            "The video is stored upright and is rotated for this theme.",
        );
    }
    rotate
}

fn turtheme_item(
    g: &Graph,
    b: &mut Builder,
    i: usize,
    item: &Object,
    video: &mut Option<(String, Option<(u32, u32)>)>,
) {
    let kind = g.str(item, "TypeName").unwrap_or("?").to_string();
    let data = g.obj(item, "m_data");
    let data_name = data.and_then(|d| g.str(d, "DataName")).unwrap_or("");
    let sub = data.and_then(|d| g.str(d, "SubName")).unwrap_or("");
    let element = if data_name.is_empty() || data_name == "StaticText" {
        format!("#{} {kind}", i + 1)
    } else if sub.is_empty() {
        format!("#{} {kind} {data_name}", i + 1)
    } else {
        format!("#{} {kind} {data_name} {sub}", i + 1)
    };
    if g.bool(item, "hide") == Some(true) {
        b.report.lost(
            element,
            "im Original ausgeblendet",
            "hidden in the original",
        );
        return;
    }
    let x = g.int(item, "posX").unwrap_or(0) as f32;
    let y = g.int(item, "posY").unwrap_or(0) as f32;
    let revert = g.bool(item, "revert") == Some(true);
    let mut why: Vec<(String, String)> = Vec::new();
    let full = b.full() >= de_theme::package::MAX_LAYERS;
    if full {
        b.report.lost(element, "zu viele Ebenen", "too many layers");
        return;
    }

    match kind.as_str() {
        "Image" | "Animation" => {
            let bytes = g
                .bitmap(item, "bitmap")
                .or_else(|| g.bitmap(item, "O_bitmap"));
            let Some(bytes) = bytes else {
                b.report
                    .lost(element, "kein Bild in der Datei", "no image in the file");
                return;
            };
            let file = g
                .str(item, "ImgName")
                .filter(|n| !n.is_empty())
                .map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n).to_string())
                .unwrap_or_else(|| format!("bild{}.png", i + 1));
            let file = if file.contains('.') {
                file
            } else {
                format!("{file}.png")
            };
            let Some((src, iw, ih)) = b.image(&file, bytes) else {
                b.report.lost(
                    element,
                    "Bild ist beschädigt oder zu groß",
                    "image is damaged or too large",
                );
                return;
            };
            let rect = b.rect(x, y, iw as f32, ih as f32);
            if kind == "Animation"
                && let Some((v, size)) = video.take()
            {
                let crop = video_crop(g, item);
                // The crop is rotated; its size counts.
                let cut = match (size, &crop) {
                    (Some((vw, vh)), Some(c)) => Some((
                        (c.w * vw as f32).round() as u32,
                        (c.h * vh as f32).round() as u32,
                    )),
                    (s, _) => s,
                };
                let rotate = turn_video(b, cut, (iw as f32, ih as f32));
                b.push(Layer::Video {
                    rect,
                    src: v,
                    cover: true,
                    poster: Some(src),
                    crop,
                    rotate,
                });
            } else {
                b.push(Layer::Image {
                    rect,
                    src,
                    cover: false,
                });
                if kind == "Animation" {
                    why.push((
                        "Video als Standbild (erstes Bild)".into(),
                        "video shown as a still (first frame)".into(),
                    ));
                }
            }
            b.result(&element, why);
        }
        "Text" | "Data" => {
            let Some(d) = data else {
                b.report.lost(element, "keine Daten", "no data");
                return;
            };
            let font = g.obj(item, "fontConfig");
            let fam = font
                .and_then(|f| g.str(f, "name"))
                .unwrap_or("Microsoft YaHei")
                .to_string();
            let bold = font.and_then(|f| g.bool(f, "isBold")).unwrap_or(false);
            let pt = font.and_then(|f| g.float(f, "size")).unwrap_or(24.0) as f32;
            let px = pt * 96.0 / 72.0;
            let col = font
                .map(|f| color_or(g, f, "color", [128, 128, 128, 255], &mut why))
                .unwrap_or([128, 128, 128, 255]);
            let align = match font
                .and_then(|f| g.obj(f, "alignment"))
                .and_then(|a| g.int(a, "index"))
                .unwrap_or(0)
            {
                1 => Align::Center,
                2 => Align::Right,
                _ => Align::Left,
            };
            // Color gradient: GrDirection 1–4 = GDI+ gradient type + 1 (horizontal, vertical,
            // diagonal, diagonal backwards), from `color` to `GrColor` across the text box.
            // Diagonal (3) was measured on the preview image, the others are derived.
            let mut gradient: Option<([u8; 4], u8)> = None;
            if let Some(f) = font {
                if g.float(f, "interval").unwrap_or(0.0).abs() > 0.01 {
                    why.push((
                        "Buchstabenabstand nicht übernommen".into(),
                        "letter spacing not imported".into(),
                    ));
                }
                match (g.int(f, "GrDirection").unwrap_or(0), color(g, f, "GrColor")) {
                    (0, _) => {}
                    (d @ 1..=4, Some((c2, _))) => {
                        if c2 != col {
                            gradient = Some((c2, (d - 1) as u8));
                            if d != 3 {
                                why.push((
                                    "Richtung des Farbverlaufs abgeleitet, nicht am Original geprüft"
                                        .into(),
                                    "gradient direction derived, not checked against the original"
                                        .into(),
                                ));
                            }
                        }
                    }
                    (_, None) => {}
                    _ => why.push((
                        "Farbverlauf als einfarbiger Text".into(),
                        "gradient shown as a single colour".into(),
                    )),
                }
            }
            let mut style = b.style(&fam, bold, px, col, align, &mut why);
            style.gdi = true;
            if let Some((c2, d)) = gradient {
                style.gradient = colors::hex(c2);
                style.gradient_dir = d;
            }
            let rect = b.text_rect(x, y, px, align, 1.25);
            let show_unit = g.bool(d, "ShowUnit").unwrap_or(true);
            if kind == "Text" || data_name == "StaticText" || data_name.is_empty() {
                let text = g
                    .str(d, "_Value")
                    .or_else(|| g.str(d, "ValueWithUnit"))
                    .unwrap_or("")
                    .to_string();
                if text.trim().is_empty() {
                    b.report.lost(element, "leerer Text", "empty text");
                    return;
                }
                b.push(Layer::Text { rect, text, style });
                b.result(&element, why);
                return;
            }
            if let Some((token, differs)) = system_text_token(data_name) {
                if token.starts_with("{weather.") {
                    why.push((
                        "Wetter von Open-Meteo in eigener Wortwahl".into(),
                        "weather from Open-Meteo in its own wording".into(),
                    ));
                } else if differs {
                    why.push((
                        "Name in eigener Schreibweise".into(),
                        "name in its own spelling".into(),
                    ));
                }
                b.push(Layer::Text {
                    rect,
                    text: token.into(),
                    style,
                });
                b.result(&element, why);
                return;
            }
            match bind_turtheme(data_name, sub) {
                Bind::Sensor(s, r) => {
                    if r != Some(UNIT_DIFF) {
                        reason(r, &mut why);
                    }
                    let (format, unit, exact) = turtheme_format(data_name, s);
                    if !exact {
                        reason(Some(UNIT_DIFF), &mut why);
                    }
                    // The TURZX app always shows data rates with a unit, even when `ShowUnit` = no
                    // (stored texts "0KB/s" in several themes).
                    let suffix = if show_unit || format == ValueFormat::KbS {
                        unit.to_string()
                    } else {
                        String::new()
                    };
                    if g.bool(item, "fahrenheit") == Some(true) {
                        why.push(("°C statt °F".into(), "°C instead of °F".into()));
                    }
                    b.push(Layer::Sensor {
                        rect,
                        sensor: s.into(),
                        format,
                        prefix: String::new(),
                        suffix,
                        style,
                    });
                    dedupe(&mut why);
                    b.result(&element, why);
                }
                Bind::Clock(f, r) => {
                    reason(r, &mut why);
                    b.push(Layer::Clock {
                        rect,
                        format: f,
                        style,
                    });
                    b.result(&element, why);
                }
                Bind::Lost(de, en) => b.report.lost(element, de, en),
            }
        }
        "StatuBar" => {
            let Some(sensor) = bar_sensor(g, b, data_name, sub, &element, &mut why) else {
                return;
            };
            let len = g.int(item, "width").unwrap_or(200).max(1) as f32;
            let thick = g.int(item, "height").unwrap_or(30).max(1) as f32;
            let dir = g.int(item, "direction").unwrap_or(0);
            let (rect, vertical) = match dir {
                2 | 3 => (b.rect(x, y, thick, len), true),
                _ => (b.rect(x, y, len, thick), false),
            };
            // Measured on the preview image: 0 fills from the left, 3 from the bottom. 1 and 2
            // (from the right or from the top) are only derived.
            let mut fx = de_theme::model::Fx {
                reverse: matches!(dir, 1 | 2) != revert,
                ..Default::default()
            };
            if matches!(dir, 1 | 2) || revert {
                why.push((
                    "Füllrichtung abgeleitet, nicht am Original geprüft".into(),
                    "fill direction derived, not checked against the original".into(),
                ));
            }
            if g.bool(item, "useSubsection").unwrap_or(true) {
                // Strips every 8 pixels (6 bright, 2 gap), measured on the preview image.
                fx.segments = ((len / 8.0).round() as u32).clamp(2, 200);
            }
            if g.bool(item, "useGradient") == Some(true) {
                why.push((
                    "Farbverlauf als eine Farbe".into(),
                    "gradient shown as one colour".into(),
                ));
            }
            let fg = color_or(g, item, "FrontColor", [128, 0, 128, 255], &mut why);
            let bg = if g.bool(item, "trBack") == Some(true) {
                [0, 0, 0, 0]
            } else {
                color_or(g, item, "BackColor", [0, 0, 0, 255], &mut why)
            };
            let radius = g.int(item, "radius").unwrap_or(0).max(0) as f32 / b.h;
            let (min, max) = range_of(sensor);
            b.push_fx(
                Layer::Bar {
                    rect,
                    sensor: sensor.into(),
                    min,
                    max,
                    color: colors::hex(fg),
                    background: colors::hex(bg),
                    radius,
                    vertical,
                },
                fx,
            );
            b.result(&element, why);
        }
        "ArchBar" => {
            let Some(sensor) = bar_sensor(g, b, data_name, sub, &element, &mut why) else {
                return;
            };
            let d = g.int(item, "diameter").unwrap_or(200).max(2) as f32;
            let mut aw = g.int(item, "archWidth").unwrap_or(20).max(1);
            if aw % 2 == 0 {
                aw += 1;
            }
            let aw = aw as f32;
            let start = g.float(item, "startPer").unwrap_or(0.0) as f32 * 3.6;
            let sweep = g
                .float(item, "totalAngel")
                .unwrap_or(360.0)
                .clamp(1.0, 360.0) as f32;
            let mut fx = de_theme::model::Fx::default();
            if g.bool(item, "useBlock").unwrap_or(true) {
                // A block every 20° (16° bright, 4° gap), measured on the preview image.
                fx.segments = ((sweep / 20.0).round() as u32).clamp(2, 72);
            }
            fx.square = g.bool(item, "round") != Some(true);
            if revert {
                why.push((
                    "füllt im Original vom Ende her".into(),
                    "fills from the end in the original".into(),
                ));
            }
            let fg = color_or(g, item, "FrontColor", [128, 0, 128, 255], &mut why);
            let bg = if g.bool(item, "trBack") == Some(true) {
                [0, 0, 0, 0]
            } else {
                color_or(g, item, "BackColor", [211, 211, 211, 255], &mut why)
            };
            let (min, max) = range_of(sensor);
            let rect = b.rect(x - aw / 2.0, y - aw / 2.0, d + aw, d + aw);
            b.push_fx(
                Layer::Ring {
                    rect,
                    sensor: sensor.into(),
                    min,
                    max,
                    color: colors::hex(fg),
                    background: colors::hex(bg),
                    thickness: aw / b.h,
                    start,
                    sweep,
                },
                fx,
            );
            b.result(&element, why);
        }
        "Chart" => {
            let Some(sensor) = bar_sensor(g, b, data_name, sub, &element, &mut why) else {
                return;
            };
            let cw = g.int(item, "_width").unwrap_or(300).max(2) as f32;
            let ch = g.int(item, "_height").unwrap_or(200).max(2) as f32;
            let col = g.int(item, "columnWidth").unwrap_or(5).max(1) as f32;
            let maxv = g.float(item, "maxValue").unwrap_or(100.0);
            let line = color_or(g, item, "LineColor", [135, 206, 235, 255], &mut why);
            let mut fx = de_theme::model::Fx::default();
            if let Some((c, _)) = color(g, item, "FillColor") {
                fx.fill = colors::hex(c);
            }
            let bw = g.int(item, "borderWidth").unwrap_or(0).max(0) as f32;
            if bw > 0.0
                && let Some((c, _)) = color(g, item, "BorderColor")
            {
                fx.border = colors::hex(c);
                fx.border_width = bw / b.h;
            }
            let lw = g.int(item, "lineWidth").unwrap_or(0).max(0) as f32;
            if lw > 0.0 {
                fx.line_width = lw / b.h;
            }
            let points = ((cw / col).round() as u32).clamp(2, 3600);
            // Data rates are given in KB/s in the original, in our sensors in byte/s.
            let scale = match de_sensors::unit_of(sensor) {
                Some(de_sensors::Unit::BytesPerSec) => 1024.0,
                _ => 1.0,
            };
            let (min, mut max) = (0.0, maxv * scale);
            if max <= min {
                max = range_of(sensor).1;
            }
            b.push_fx(
                Layer::Graph {
                    rect: b.rect(x, y, cw, ch),
                    sensor: sensor.into(),
                    min,
                    max,
                    color: colors::hex(line),
                    points,
                },
                fx,
            );
            b.result(&element, why);
        }
        "Clock" => needle(g, b, i, item, data_name, sub, &element),
        _ => b
            .report
            .lost(element, "unbekannte Elementart", "unknown element type"),
    }
}

/// Sensor for bars, rings and gradients; lost for clock data or unknown values. Crop that the
/// manufacturer app cuts out when converting from the video (`crop.rect`, in pixels of the source
/// video `SWith` × `SHeight`). With `potritMode` it is in the portrait rotated video (rotated 90°
/// clockwise). Measured on the video that the manufacturer app made from it. `None`: whole video or
/// invalid specifications.
fn video_crop(g: &Graph, item: &Object) -> Option<de_theme::model::Rect> {
    let sw = g.int(item, "SWith")? as f32;
    let sh = g.int(item, "SHeight")? as f32;
    let r = g.obj(item, "crop").and_then(|c| g.obj(c, "rect"))?;
    let (x, y, w, h) = (
        g.int(r, "x")? as f32,
        g.int(r, "y")? as f32,
        g.int(r, "width")? as f32,
        g.int(r, "height")? as f32,
    );
    if sw <= 0.0 || sh <= 0.0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    // Portrait: x/width run over the height of the video (from the bottom), y/height over the
    // width.
    let (cx, cy, cw, ch) = if g.bool(item, "potritMode") == Some(true) {
        (y, sh - (x + w), h, w)
    } else {
        (x, y, w, h)
    };
    if cx < 0.0 || cy < 0.0 || cx + cw > sw + 0.5 || cy + ch > sh + 0.5 {
        return None;
    }
    let c = de_theme::model::Rect {
        x: cx / sw,
        y: cy / sh,
        w: (cw / sw).min(1.0 - cx / sw),
        h: (ch / sh).min(1.0 - cy / sh),
    };
    let whole = c.x < 0.001 && c.y < 0.001 && c.w > 0.999 && c.h > 0.999;
    (!whole).then_some(c)
}

/// Pointer with image ("Clock"): The image is positioned via `posX/posY` (in screen pixels)
/// relative to the pivot `centerX/centerY`. It is already stored at screen size (`zoom_rate`
/// applies only in the manufacturer's editor: for the ROG theme 0.48, image 20 × 167, pivot 138 px
/// below the tip – fits unzoomed to the needle in the preview image). `angle` is the angle at the
/// smallest value (0 = top, clockwise), `endAngle` the sweep to the largest value – read off the
/// analog clock from turzx_screen_themes (0/360) and the ROG tachometer needle (235/250, matches
/// the scale in the stored preview image).
///
/// The display engine rotates layers around their center. Therefore the image is placed in a
/// transparent area whose center is the pivot.
fn needle(
    g: &Graph,
    b: &mut Builder,
    i: usize,
    item: &Object,
    data_name: &str,
    sub: &str,
    element: &str,
) {
    let mut why: Vec<(String, String)> = Vec::new();
    // Clock hand: `TIME` with `h_12`/`h_24`/`h`, `m` or `s`.
    let hand = if matches!(bind_turtheme(data_name, sub), Bind::Clock(..)) {
        match sub {
            "h_12" | "h" => Some(("clock.hour12", 12.0)),
            "h_24" => Some(("clock.hour24", 24.0)),
            "m" => Some(("clock.minute", 60.0)),
            "s" => Some(("clock.second", 60.0)),
            _ => {
                b.report.lost(
                    element,
                    "Zeiger nach diesem Uhrwert gibt es in Display Engine nicht",
                    "needles driven by this time value are not supported",
                );
                return;
            }
        }
    } else {
        None
    };
    let sensor = match hand {
        Some((id, _)) => id,
        None => match bar_sensor(g, b, data_name, sub, element, &mut why) {
            Some(s) => s,
            None => return,
        },
    };
    let Some(bytes) = g
        .bitmap(item, "O_bitmap")
        .or_else(|| g.bitmap(item, "bitmap"))
    else {
        b.report
            .lost(element, "kein Bild in der Datei", "no image in the file");
        return;
    };
    let Ok(img) = image::load_from_memory(bytes).map(|i| i.to_rgba8()) else {
        b.report
            .lost(element, "Bild ist beschädigt", "image is damaged");
        return;
    };
    let (cx, cy) = (
        g.int(item, "centerX").unwrap_or(0) as f32,
        g.int(item, "centerY").unwrap_or(0) as f32,
    );
    let (px, py) = (
        g.int(item, "posX").unwrap_or(0) as f32,
        g.int(item, "posY").unwrap_or(0) as f32,
    );
    if g.bool(item, "moveOpoint") == Some(true)
        || g.int(item, "o_X").unwrap_or(0) != 0
        || g.int(item, "o_Y").unwrap_or(0) != 0
    {
        why.push((
            "verschobener Drehpunkt nicht übernommen".into(),
            "moved pivot not taken over".into(),
        ));
    }
    // Distance from the pivot to the farthest image corner.
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let (ox, oy) = (px, py);
    let r = [(ox, oy), (ox + iw, oy), (ox, oy + ih), (ox + iw, oy + ih)]
        .iter()
        .map(|(x, y)| (x * x + y * y).sqrt())
        .fold(1.0f32, f32::max)
        .ceil();
    let side = (2.0 * r) as u32;
    if side > crate::common::MAX_IMAGE_SIDE {
        b.report
            .lost(element, "Bild ist zu groß", "image is too large");
        return;
    }
    let mut pad = image::RgbaImage::new(side, side);
    image::imageops::overlay(
        &mut pad,
        &img,
        (r + ox).round() as i64,
        (r + oy).round() as i64,
    );
    let mut png = Vec::new();
    if image::DynamicImage::ImageRgba8(pad)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .is_err()
    {
        b.report
            .lost(element, "Bild ist beschädigt", "image is damaged");
        return;
    }
    let file = g
        .str(item, "ImgName")
        .filter(|n| !n.is_empty())
        .map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n).to_string())
        .unwrap_or_else(|| format!("zeiger{}.png", i + 1));
    let file = match file.rsplit_once('.') {
        Some((stem, _)) => format!("{stem}.png"),
        None => format!("{file}.png"),
    };
    let Some((src, _, _)) = b.image(&file, &png) else {
        b.report.lost(
            element,
            "Bild ist beschädigt oder zu groß",
            "image is damaged or too large",
        );
        return;
    };
    let rect = b.rect(cx - r, cy - r, 2.0 * r, 2.0 * r);
    let mut start = g.int(item, "angle").unwrap_or(0) as f32 % 360.0;
    if start > 180.0 {
        start -= 360.0;
    }
    let sweep = (g.int(item, "endAngle").unwrap_or(360) as f32).clamp(-720.0, 720.0);
    let (min, max) = hand.map_or_else(|| range_of(sensor), |(_, max)| (0.0, max));
    let fx = de_theme::model::Fx {
        rotate: start,
        rotate_from: sensor.into(),
        rotate_min: min,
        rotate_max: max,
        rotate_sweep: sweep,
        ..Default::default()
    };
    b.push_fx(
        Layer::Image {
            rect,
            src,
            cover: false,
        },
        fx,
    );
    b.result(element, why);
}

fn bar_sensor(
    _g: &Graph,
    b: &mut Builder,
    name: &str,
    sub: &str,
    element: &str,
    why: &mut Vec<(String, String)>,
) -> Option<&'static str> {
    match bind_turtheme(name, sub) {
        Bind::Sensor(s, r) => {
            if let Some(r) = r
                && r != UNIT_DIFF
            {
                reason(Some(r), why);
            }
            let unit = de_sensors::unit_of(s);
            if !matches!(unit, Some(de_sensors::Unit::Percent)) {
                why.push((
                    "Skala geschätzt (Original rechnet intern um)".into(),
                    "scale estimated (the original converts internally)".into(),
                ));
            }
            Some(s)
        }
        Bind::Clock(..) => {
            b.report.lost(
                element,
                "Uhrzeit als Balken gibt es nicht",
                "time as a bar is not supported",
            );
            None
        }
        Bind::Lost(de, en) => {
            b.report.lost(element, de, en);
            None
        }
    }
}

fn dedupe(v: &mut Vec<(String, String)>) {
    let mut seen = Vec::new();
    v.retain(|x| {
        if seen.contains(x) {
            false
        } else {
            seen.push(x.clone());
            true
        }
    });
}

// ---------------------------------------------------------------------------- .data

pub fn import_data(bytes: &[u8], file_stem: &str) -> Result<Imported, ConvertError> {
    let g = nrbf::parse(bytes)?;
    let root = g.root().ok_or(ConvertError::NotTheme)?;
    if !root.class.ends_with("ThemeConfig") {
        return Err(ConvertError::NotTheme);
    }
    check_classes(&g, &root.class)?;
    let back = g
        .bitmap(root, "backImg")
        .ok_or(ConvertError::NoBackground)?;
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(back))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .ok_or(ConvertError::NoBackground)?;
    if !(16..=4096).contains(&w) || !(16..=4096).contains(&h) {
        return Err(ConvertError::Canvas(w as i64, h as i64));
    }
    let mut b = Builder::new(w, h, file_stem);
    b.pkg.theme.meta.tags = vec!["turzx".into()];
    b.report.note(
        "Texte können um wenige Pixel anders sitzen, weil Windows-GDI+ Schrift etwas anders setzt.",
        "Text may sit a few pixels off because Windows GDI+ lays out text slightly differently.",
    );

    // 1. Background
    match b.image("hintergrund.png", back) {
        Some((src, iw, ih)) => {
            let rect = b.rect(0.0, 0.0, iw as f32, ih as f32);
            b.push(Layer::Image {
                rect,
                src,
                cover: false,
            });
            b.report.taken("Hintergrund");
        }
        None => return Err(ConvertError::NoBackground),
    }
    // 2. OSD layer
    let osd = if g.bool(root, "useOsdWithFontBack") == Some(true) {
        g.bitmap(root, "osdWithFontBack")
            .or_else(|| g.bitmap(root, "osdImg"))
    } else {
        g.bitmap(root, "osdImg")
    };
    if let Some(osd) = osd {
        match b.image("ebene.png", osd) {
            Some((src, iw, ih)) => {
                let rect = b.rect(0.0, 0.0, iw.min(w) as f32, ih.min(h) as f32);
                b.push(Layer::Image {
                    rect,
                    src,
                    cover: true,
                });
                b.report.taken("OSD");
            }
            None => b
                .report
                .lost("OSD", "Bild ist beschädigt", "image is damaged"),
        }
    }
    let mut why = Vec::new();
    // 3. Fixed texts (tips), centered in the box
    for (i, tip) in list_of(&g, root, "tipList").iter().enumerate() {
        let element = format!("Text {}", i + 1);
        let text = g.str(tip, "content").unwrap_or("").to_string();
        let size = g.float(tip, "size").unwrap_or(0.0) as f32;
        if text.is_empty() || size <= 0.0 {
            continue;
        }
        why.clear();
        let col = color_or(&g, tip, "color", [255, 255, 255, 255], &mut why);
        let (x, y) = (
            g.int(tip, "posX").unwrap_or(0) as f32,
            g.int(tip, "posY").unwrap_or(0) as f32,
        );
        let (tw, th) = (
            g.int(tip, "W").unwrap_or(1).max(1) as f32,
            g.int(tip, "H").unwrap_or(1).max(1) as f32,
        );
        let style = b.style("Arial", true, size.max(6.0), col, Align::Center, &mut why);
        let rect = b.rect(x, y, tw, th);
        b.push(Layer::Text { rect, text, style });
        b.result(&element, std::mem::take(&mut why));
    }
    // 4. Values of the groups
    for group in list_of(&g, root, "groupList") {
        if g.bool(group, "enabled") == Some(false) {
            continue;
        }
        for item in list_of(&g, group, "itemList") {
            data_item(&g, &mut b, item);
        }
    }
    // 5. Rings
    for arc in list_of(&g, root, "archList") {
        let name = g.str(arc, "itemName").unwrap_or("?").to_string();
        let element = format!("Ring {name}");
        if g.bool(arc, "enabled") == Some(false) {
            continue;
        }
        let (r, aw) = (
            g.int(arc, "archR").unwrap_or(0) as f32,
            g.float(arc, "archWidth").unwrap_or(0.0) as f32,
        );
        if r <= 0.0 || aw <= 0.0 {
            continue;
        }
        why.clear();
        let sensor = match bind_data(&name) {
            Bind::Sensor(s, _) if de_sensors::unit_of(s) == Some(de_sensors::Unit::Percent) => s,
            Bind::Lost(de, en) => {
                b.report.lost(element, de, en);
                continue;
            }
            _ => {
                b.report
                    .lost(element, "im Original ohne Wert", "no value in the original");
                continue;
            }
        };
        let x = (g.int(arc, "posX").unwrap_or(0) + 30 - g.int(arc, "offsetX").unwrap_or(0)) as f32;
        let y = (g.int(arc, "posY").unwrap_or(0) + 30 - g.int(arc, "offsetY").unwrap_or(0)) as f32;
        let start = (g.int(arc, "startPer").unwrap_or(0).rem_euclid(100)) as f32 * 3.6 + 90.0;
        let fg = color_or(&g, arc, "frontArchColor", [255, 255, 255, 255], &mut why);
        let bg = color_or(&g, arc, "backArchColor", [64, 64, 64, 255], &mut why);
        b.push(Layer::Ring {
            rect: b.rect(x - aw / 2.0, y - aw / 2.0, r + aw, r + aw),
            sensor: sensor.into(),
            min: 0.0,
            max: 100.0,
            color: colors::hex(fg),
            background: colors::hex(bg),
            thickness: aw / b.h,
            start,
            sweep: 360.0,
        });
        b.result(&element, std::mem::take(&mut why));
    }
    // 6. Bars
    for bar in list_of(&g, root, "barList") {
        let name = g.str(bar, "itemName").unwrap_or("?").to_string();
        let element = format!("Balken {name}");
        if g.bool(bar, "enabled") == Some(false) {
            continue;
        }
        let len = g.int(bar, "length").unwrap_or(0) as f32;
        if len <= 0.0 {
            continue;
        }
        why.clear();
        let (sensor, max) = match name.as_str() {
            "CpuFreq" => ("cpu.clock", 8000.0),
            n => match bind_data(n) {
                Bind::Sensor(s, _) => (s, 100.0),
                Bind::Lost(de, en) => {
                    b.report.lost(element, de, en);
                    continue;
                }
                Bind::Clock(..) => {
                    b.report
                        .lost(element, "im Original ohne Wert", "no value in the original");
                    continue;
                }
            },
        };
        if de_sensors::unit_of(sensor) != Some(de_sensors::Unit::Percent) && sensor != "cpu.clock" {
            why.push(("Skala geschätzt".into(), "scale estimated".into()));
        }
        let hgt = match g.int(bar, "height").unwrap_or(0) {
            n if n > 0 => n as f32,
            _ => 13.0,
        };
        let x = g.int(bar, "posX").unwrap_or(0) as f32;
        let y = g.int(bar, "posY").unwrap_or(0) as f32;
        let fg = color_or(&g, bar, "frontColor", [255, 255, 255, 255], &mut why);
        let bg = color_or(&g, bar, "backColor", [64, 64, 64, 255], &mut why);
        let max = if sensor == "cpu.clock" {
            max
        } else {
            range_of(sensor).1.max(max)
        };
        b.push(Layer::Bar {
            rect: b.rect(x, y, len, hgt),
            sensor: sensor.into(),
            min: 0.0,
            max,
            color: colors::hex(fg),
            background: colors::hex(bg),
            radius: 0.0,
            vertical: false,
        });
        b.result(&element, why.clone());
    }
    let (pkg, report) = b.finish();
    Ok(Imported {
        package: pkg,
        report,
        format: crate::Format::TurzxData,
    })
}

fn list_of<'a>(g: &'a Graph, o: &'a Object, name: &str) -> Vec<&'a Object> {
    match g.get(o, name) {
        Value::Object(l) => g.list(l),
        _ => Vec::new(),
    }
}

fn data_item(g: &Graph, b: &mut Builder, item: &Object) {
    if g.bool(item, "enabled") == Some(false) {
        return;
    }
    let name = g.str(item, "itemName").unwrap_or("?").to_string();
    let element = format!("Wert {name}");
    let size = g
        .obj(item, "fontType")
        .and_then(|f| g.float(f, "size"))
        .unwrap_or(0.0) as f32;
    if size <= 0.0 {
        return;
    }
    let font = g.obj(item, "fontType");
    let mut why = Vec::new();
    let col = font
        .map(|f| color_or(g, f, "color", [255, 255, 255, 255], &mut why))
        .unwrap_or([255, 255, 255, 255]);
    let interval = font.and_then(|f| g.int(f, "interval")).unwrap_or(0);
    let long = g.bool(item, "isLongStr") == Some(true);
    let len = g.int(item, "strLen").unwrap_or(0).max(0);
    let x = g.int(item, "posX").unwrap_or(0) as f32;
    let y = g.int(item, "posY").unwrap_or(0) as f32;
    let px = size.max(6.0);
    // Character cell from the file: digits fill their height `H` (Arial digits are 0.716 em tall,
    // which matches size). Our text sits vertically centered in the rectangle, i.e. exactly in the
    // cell.
    let cell_h = font
        .and_then(|f| g.int(f, "H"))
        .filter(|h| *h > 0)
        .map_or(px * 0.716, |h| h as f32);
    let numeric = !long && interval > 0 && len > 0;
    // Numbers are right-aligned in `strLen` cells ("xx846": two empty cells at the front).
    let align = if numeric { Align::Right } else { Align::Left };
    let style = b.style("Arial", true, px, col, align, &mut why);
    let rect = if numeric {
        b.rect(x, y, (interval * len) as f32, cell_h)
    } else {
        Rect {
            h: cell_h / b.h,
            ..b.text_rect(x, y, px, Align::Left, 1.2)
        }
    };
    // Arial digits are 0.556 em wide; if the cell width deviates significantly, the digits stand
    // more closely or more widely than in the original.
    if numeric && (interval as f32 - px * 0.556).abs() > 1.5 {
        why.push((
            "Ziffern in normalem Abstand statt in festen Zellen".into(),
            "digits with normal spacing instead of fixed cells".into(),
        ));
    }
    if let Some((token, _)) = system_text_token(&name) {
        // Weather (and names) as text; long texts are left-aligned.
        let mut style = style;
        style.align = Align::Left;
        why.push((
            "Wetter von Open-Meteo in eigener Wortwahl".into(),
            "weather from Open-Meteo in its own wording".into(),
        ));
        dedupe(&mut why);
        b.push(Layer::Text {
            rect,
            text: token.into(),
            style,
        });
        b.result(&element, why);
        return;
    }
    match bind_data(&name) {
        Bind::Sensor(s, r) => {
            // Numbers like the original: the unit sits on the background.
            let format = match name.as_str() {
                "CpuFreq" => ValueFormat::Ghz,
                "RamValue" | "GpuRam" => ValueFormat::Mb,
                "InternetUp" | "InternetDown" => ValueFormat::MbS,
                _ => value_format(s, false).0,
            };
            if r != Some(UNIT_DIFF) {
                reason(r, &mut why);
            }
            dedupe(&mut why);
            b.push(Layer::Sensor {
                rect,
                sensor: s.into(),
                format,
                prefix: String::new(),
                suffix: String::new(),
                style,
            });
            b.result(&element, why);
        }
        Bind::Clock(f, r) => {
            reason(r, &mut why);
            b.push(Layer::Clock {
                rect,
                format: f,
                style,
            });
            b.result(&element, why);
        }
        Bind::Lost(de, en) => {
            // Own fields show the manufacturer's stored text.
            let text = g.str(item, "valueStr").unwrap_or("").trim().to_string();
            if (name.starts_with("Custom") || name.starts_with("userDefine")) && !text.is_empty() {
                let mut style = style;
                style.align = Align::Left;
                b.push(Layer::Text { rect, text, style });
                b.result(&element, why);
            } else {
                b.report.lost(element, de, en);
            }
        }
    }
}

#[cfg(test)]
mod video_tests {
    use super::find_video;

    #[test]
    fn finds_video_in_vendor_folder_but_not_on_network_or_h264() {
        let root = std::env::temp_dir().join(format!("de-video-{}", std::process::id()));
        let theme_dir = root.join("theme").join("4801920");
        let video_dir = root.join("video").join("4801920");
        std::fs::create_dir_all(&theme_dir).unwrap();
        std::fs::create_dir_all(&video_dir).unwrap();
        let theme = theme_dir.join("T.turtheme");
        std::fs::write(&theme, b"x").unwrap();
        std::fs::write(video_dir.join("Clip_1920x480.mp4"), b"mp4").unwrap();
        std::fs::write(video_dir.join("Roh_123.h264"), b"h264").unwrap();
        // Name from the display, folder from the folder structure of the manufacturer app
        assert_eq!(
            find_video(&["/mnt/UDISK/video/Clip_1920x480.mp4"], &theme),
            Some(video_dir.join("Clip_1920x480.mp4"))
        );
        // raw .h264 files are not counted, network paths are not touched
        assert_eq!(find_video(&["Roh_123.h264"], &theme), None);
        assert_eq!(find_video(&[r"\server\share\x.mp4"], &theme), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
