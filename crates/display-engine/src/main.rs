// SPDX-License-Identifier: GPL-3.0-or-later
//! Display Engine – Kommandozeile.

mod bench;
mod cli;
mod device;
mod errors;
mod remote;
mod window;

use clap::Parser;
use cli::{
    BrightnessArgs, Cli, Command, DeviceOpts, FitArg, OutputArgs, PatternArg, PlacementArgs,
    PlayArgs, ShowArgs, Target, TestpatternArgs,
};
use de_devices::catalog::{Catalog, Model, Status};
use de_devices::display::Display;
use de_devices::virtual_display::VirtualDisplay;
use de_render::{
    Fit, Placement, Rotation, compose, design_size, design_to_framebuffer, patterns,
    visible_in_design,
};
use errors::{AppError, AppResult};
use image::RgbaImage;
use serde::Serialize;
use std::path::Path;

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("Fehler: {e}");
        std::process::exit(e.exit_code());
    }
}

fn run(cli: Cli) -> AppResult<()> {
    match cli.command {
        Command::Models { json } => models(json),
        Command::Devices { json } => devices(json),
        Command::Show(args) => show(args),
        Command::Brightness(args) => brightness(args),
        Command::Testpattern(args) => testpattern(args),
        Command::Play(args) => play(args),
        Command::Bench(args) => bench::run(args),
        Command::Sensors { watch, json } => sensors(watch, json),
        Command::Theme(cmd) => theme(cmd),
        Command::Status { json } => remote::status(json),
        Command::Library { json } => remote::library(json),
        Command::Put { item, on } => remote::put(item, on),
        Command::Light { percent, on } => remote::light(percent, on),
        Command::Playlist(c) => remote::playlist(c),
        Command::Profile(c) => remote::profile(c),
        Command::Autostart { state } => remote::autostart(state),
        Command::Open { page } => remote::open(page),
    }
}

fn theme(cmd: cli::ThemeCmd) -> AppResult<()> {
    use de_theme::Package;
    let load =
        |p: &Path| Package::load(p).map_err(|e| AppError::Runtime(format!("{}: {e}", p.display())));
    match cmd {
        cli::ThemeCmd::Check { path } => {
            let p = load(&path)?;
            let t = &p.theme;
            println!(
                "OK: „{}“, {}×{}, {} Ebenen, {} Dateien, Sensoren: {}",
                t.meta.name,
                t.canvas.width,
                t.canvas.height,
                t.layers.len(),
                p.assets.len(),
                de_theme::Renderer::new(p.clone(), true)
                    .sensors()
                    .join(", ")
            );
            Ok(())
        }
        cli::ThemeCmd::Pack { dir, out } => {
            let p = load(&dir)?;
            p.save(&out)
                .map_err(|e| AppError::Runtime(format!("{}: {e}", out.display())))?;
            println!("Gespeichert: {}", out.display());
            Ok(())
        }
        cli::ThemeCmd::Render { path, out, english } => {
            let mut rd = de_theme::Renderer::new(load(&path)?, !english);
            let ids = rd.sensors();
            let mut hub = de_sensors::Hub::new();
            hub.read(&ids);
            std::thread::sleep(std::time::Duration::from_millis(500));
            let img = rd.render(&hub.read(&ids), &de_theme::clock::now());
            img.save(&out)
                .map_err(|e| AppError::Runtime(format!("{}: {e}", out.display())))?;
            println!("Gespeichert: {}", out.display());
            Ok(())
        }
        cli::ThemeCmd::Import {
            src,
            out,
            english,
            preview,
        } => {
            let i = de_convert::import(&src).map_err(|e| {
                AppError::Runtime(format!("{}: {}", src.display(), e.message(!english)))
            })?;
            print!("{}", i.report.to_text(!english));
            if let Some(pv) = preview {
                let mut rd = de_theme::Renderer::new(i.package.clone(), !english);
                let img = rd.render(&de_convert::sample_values(), &de_theme::clock::now());
                img.save(&pv)
                    .map_err(|e| AppError::Runtime(format!("{}: {e}", pv.display())))?;
            }
            i.package
                .save(&out)
                .map_err(|e| AppError::Runtime(format!("{}: {e}", out.display())))?;
            println!("Gespeichert: {}", out.display());
            Ok(())
        }
        cli::ThemeCmd::ExportTuring { path, out, english } => {
            let p = load(&path)?;
            let r = de_convert::export_turing(&p, &out).map_err(|e| {
                AppError::Runtime(format!("{}: {}", out.display(), e.message(!english)))
            })?;
            print!("{}", r.to_text(!english));
            println!("Gespeichert: {}", out.display());
            Ok(())
        }
    }
}

fn sensors(watch: bool, json: bool) -> AppResult<()> {
    let mut hub = de_sensors::Hub::new();
    let list = hub.list();
    let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
    // Raten (Last, Netz) brauchen einen Abstand zwischen zwei Messungen.
    hub.read(&ids);
    std::thread::sleep(std::time::Duration::from_secs(1));
    loop {
        let r = hub.read(&ids);
        if json {
            println!("{}", serde_json::to_string(&r).unwrap_or_default());
        } else {
            for s in &list {
                if let Some(v) = r.get(&s.id) {
                    println!(
                        "{:<22} {:<24} {}",
                        s.id,
                        s.label_de,
                        de_sensors::format(*v, s.unit, true)
                    );
                }
            }
        }
        if !watch {
            return Ok(());
        }
        if !json {
            println!();
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

fn status_id(s: Status) -> &'static str {
    match s {
        Status::Bestaetigt => "bestaetigt",
        Status::ExternBestaetigt => "extern_bestaetigt",
        Status::Ungeprueft => "ungeprueft",
    }
}

#[derive(Serialize)]
struct ModelRow<'a> {
    id: &'a str,
    vendor: &'a str,
    name: &'a str,
    width: u32,
    height: u32,
    status: &'static str,
}

fn models(json: bool) -> AppResult<()> {
    let cat = Catalog::builtin();
    if json {
        let rows: Vec<ModelRow> = cat
            .models()
            .iter()
            .map(|m| ModelRow {
                id: &m.id,
                vendor: &m.vendor,
                name: &m.name,
                width: m.framebuffer.width,
                height: m.framebuffer.height,
                status: status_id(m.status),
            })
            .collect();
        let s =
            serde_json::to_string_pretty(&rows).map_err(|e| AppError::Runtime(e.to_string()))?;
        println!("{s}");
    } else {
        println!(
            "{:<22} {:<26} {:>11}  Status",
            "Modell-ID", "Name", "Auflösung"
        );
        for m in cat.models() {
            let res = format!("{}×{}", m.framebuffer.width, m.framebuffer.height);
            println!(
                "{:<22} {:<26} {:>11}  {}",
                m.id,
                format!("{} {}", m.vendor, m.name),
                res,
                m.status.label_de()
            );
        }
    }
    Ok(())
}

pub(crate) fn find_model(id: &str) -> AppResult<Model> {
    let cat = Catalog::builtin();
    if let Some(m) = cat.find(id) {
        return Ok(m.clone());
    }
    let tips = cat.suggest(id);
    let hint = if tips.is_empty() {
        "Alle Modelle zeigt `de models`.".to_string()
    } else {
        format!("Meinten Sie: {}?", tips.join(", "))
    };
    Err(AppError::Usage(format!(
        "Unbekanntes Modell „{id}“. {hint}"
    )))
}

pub(crate) fn load_image(path: &Path) -> AppResult<RgbaImage> {
    let shown = path.display();
    let mut reader = image::ImageReader::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            AppError::Usage(format!("Bilddatei „{shown}“ nicht gefunden."))
        }
        _ => AppError::Runtime(format!("Bilddatei „{shown}“ lässt sich nicht öffnen: {e}")),
    })?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    reader.limits(limits);
    let reader = reader.with_guessed_format().map_err(|e| {
        AppError::Runtime(format!("Bilddatei „{shown}“ lässt sich nicht lesen: {e}"))
    })?;
    let img = reader.decode().map_err(|e| {
        AppError::Runtime(format!(
            "Bilddatei „{shown}“ lässt sich nicht lesen (nur PNG und JPEG, höchstens 16384 Pixel je Seite): {e}"
        ))
    })?;
    Ok(img.to_rgba8())
}

pub(crate) fn placement(a: &PlacementArgs) -> Placement {
    Placement {
        fit: match a.fit {
            FitArg::Fill => Fit::Fill,
            FitArg::Contain => Fit::Contain,
            FitArg::Stretch => Fit::Stretch,
        },
        zoom: a.zoom as f32 / 100.0,
        offset: a.offset,
        rotation: Rotation::from_degrees(a.rotate).expect("vom Parser geprüft"),
        vendor_canvas: false,
    }
}

/// Ein geöffnetes Ziel: virtuell oder echt.
enum Sink {
    Virtual(Box<VirtualDisplay>),
    Device(Box<device::RealDisplay>, String),
}

impl Sink {
    fn open(t: &Target, opts: &DeviceOpts) -> AppResult<Sink> {
        if let Some(id) = &t.model {
            return Ok(Sink::Virtual(Box::new(VirtualDisplay::new(find_model(
                id,
            )?))));
        }
        let key = t.device.as_deref().unwrap_or("auto");
        let found = device::select(key)?;
        device::check_consent(&found, opts.allow_unverified)?;
        let d = device::connect(&found)?;
        let label = format!(
            "{} {} ({}, Firmware {})",
            d.model().vendor,
            d.model().name,
            found.key(),
            d.firmware()
        );
        Ok(Sink::Device(Box::new(d), label))
    }

    fn display(&mut self) -> &mut dyn Display {
        match self {
            Sink::Virtual(v) => v.as_mut(),
            Sink::Device(d, _) => d.as_mut(),
        }
    }

    fn model(&mut self) -> Model {
        self.display().model().clone()
    }

    fn set_brightness(&mut self, b: u8) -> AppResult<()> {
        self.display()
            .set_brightness(b)
            .map_err(|e| AppError::Runtime(e.to_string()))
    }

    /// Zeigt das Bild; danach Speichern und Vorschau (Vorschau nur virtuell).
    fn present(&mut self, frame: &RgbaImage, rot: Rotation, out: &OutputArgs) -> AppResult<()> {
        self.display()
            .show(frame)
            .map_err(|e| AppError::Runtime(e.to_string()))?;
        if let Some(path) = &out.save {
            frame.save(path).map_err(|e| {
                AppError::Runtime(format!(
                    "„{}“ lässt sich nicht speichern: {e}",
                    path.display()
                ))
            })?;
            println!(
                "Gespeichert: {} ({}×{})",
                path.display(),
                frame.width(),
                frame.height()
            );
        }
        match self {
            Sink::Device(_, label) => println!("Gezeigt auf {label}."),
            Sink::Virtual(v) if !out.no_window => {
                let model = v.model().clone();
                let preview = window::preview_image(&model, frame, rot, v.brightness(), None);
                window::run(&model, &preview).map_err(AppError::Runtime)?;
            }
            Sink::Virtual(_) => {}
        }
        Ok(())
    }
}

fn show(args: ShowArgs) -> AppResult<()> {
    let src = load_image(&args.image)?;
    let mut sink = Sink::open(&args.target, &args.device)?;
    let model = sink.model();
    let p = placement(&args.placement);
    let frame = compose(&src, model.framebuffer, model.visible, &p);
    if let Some(b) = args.brightness {
        sink.set_brightness(b)?;
    }
    sink.present(&frame, p.rotation, &args.output)
}

fn brightness(args: BrightnessArgs) -> AppResult<()> {
    let mut sink = Sink::open(&args.target, &args.device)?;
    sink.set_brightness(args.percent)?;
    println!("Helligkeit: {} %", args.percent);
    Ok(())
}

fn testpattern(args: TestpatternArgs) -> AppResult<()> {
    let mut sink = Sink::open(&args.target, &args.device)?;
    let model = sink.model();
    let rot = Rotation::from_degrees(args.rotate).expect("vom Parser geprüft");
    let (frame, rot) = match args.pattern {
        PatternArg::Lineal => {
            let design = design_size(model.framebuffer, rot);
            let vis = visible_in_design(model.visible, model.framebuffer, rot);
            (
                design_to_framebuffer(&patterns::ruler(design, vis), rot),
                rot,
            )
        }
        PatternArg::Farben => {
            let design = design_size(model.framebuffer, rot);
            let vis = visible_in_design(model.visible, model.framebuffer, rot);
            (
                design_to_framebuffer(&patterns::colors(design, vis), rot),
                rot,
            )
        }
    };
    sink.present(&frame, rot, &args.output)
}

#[derive(Serialize)]
struct DeviceRow {
    key: String,
    vid: String,
    pid: String,
    product: Option<String>,
    model: Option<String>,
    status: Option<&'static str>,
}

#[derive(Serialize)]
struct DevicesReport {
    devices: Vec<DeviceRow>,
    vendor_apps: Vec<String>,
}

fn devices(json: bool) -> AppResult<()> {
    let found = device::list()?;
    let serial = de_devices::serial_displays::discover(&de_devices::catalog::Catalog::builtin());
    let mut rows: Vec<(DeviceRow, Option<&de_devices::catalog::Model>)> = found
        .iter()
        .map(|f| {
            (
                DeviceRow {
                    key: f.key(),
                    vid: format!("{:04x}", f.vid),
                    pid: format!("{:04x}", f.pid),
                    product: f.product.clone(),
                    model: f.model.as_ref().map(|m| m.id.clone()),
                    status: f.model.as_ref().map(|m| status_id(m.status)),
                },
                f.model.as_ref(),
            )
        })
        .collect();
    rows.extend(serial.iter().map(|s| {
        (
            DeviceRow {
                key: s.key(),
                vid: format!("{:04x}", s.port.vid),
                pid: format!("{:04x}", s.port.pid),
                product: Some(s.port.name.clone()),
                model: s.model.as_ref().map(|m| m.id.clone()),
                status: s.model.as_ref().map(|m| status_id(m.status)),
            },
            s.model.as_ref(),
        )
    }));
    let models: Vec<Option<&de_devices::catalog::Model>> = rows.iter().map(|r| r.1).collect();
    let report = DevicesReport {
        devices: rows.into_iter().map(|r| r.0).collect(),
        vendor_apps: de_devices::procs::vendor_apps_running(),
    };
    if json {
        let s =
            serde_json::to_string_pretty(&report).map_err(|e| AppError::Runtime(e.to_string()))?;
        println!("{s}");
        return Ok(());
    }
    if report.devices.is_empty() {
        println!("Kein Display gefunden. Ist es per USB angeschlossen?");
    } else {
        println!("{:<20} {:<10} {:<22} Status", "Gerät", "USB-ID", "Modell");
        for (row, m) in report.devices.iter().zip(&models) {
            let status = m.map_or("nicht im Katalog – wird nicht beschrieben", |m| {
                if m.family.is_serial() {
                    "ungeprüft, seriell – nur im Programm nutzbar"
                } else {
                    m.status.label_de()
                }
            });
            println!(
                "{:<20} {:<10} {:<22} {}",
                row.key,
                format!("{}:{}", row.vid, row.pid),
                row.model.as_deref().unwrap_or("–"),
                status
            );
        }
    }
    if !report.vendor_apps.is_empty() {
        println!(
            "\nHinweis: {} läuft. Die Hersteller-App belegt das Display; bitte vorher beenden (auch im Infobereich).",
            report.vendor_apps.join(", ")
        );
    }
    Ok(())
}

fn media_err(path: &Path, e: de_media::MediaError) -> AppError {
    match e {
        de_media::MediaError::Missing(_) => {
            AppError::Usage(format!("Datei „{}“ nicht gefunden.", path.display()))
        }
        other => AppError::Runtime(format!("„{}“: {other}", path.display())),
    }
}

/// GIF oder Video in Schleife. Jedes Bild geht als JPEG (Befehl 101). Nach dem Abziehen
/// wird gewartet und nach dem Wiederanstecken weitergespielt.
fn play_animation(args: PlayArgs) -> AppResult<()> {
    use std::time::{Duration, Instant};
    let mut source = de_media::open(&args.image).map_err(|e| media_err(&args.image, e))?;
    let p = placement(&args.placement);
    let first = device::select(&args.device)?;
    device::check_consent(&first, args.opts.allow_unverified)?;
    let key = first.key();
    let model = first.model.clone().expect("von select geprüft");
    let connect = |f: &de_devices::usb::Found| -> AppResult<device::RealDisplay> {
        let mut d = device::connect(f)?;
        if let Some(b) = args.brightness {
            d.set_brightness(b)
                .map_err(|e| AppError::Runtime(e.to_string()))?;
        }
        Ok(d)
    };
    let mut current = Some(connect(&first)?);
    println!(
        "Spielt auf {} {} ({key}). Beenden mit Strg+C.",
        model.vendor, model.name
    );
    let (mut frames, mut t_stat) = (0u32, Instant::now());
    let mut next = Instant::now();
    let mut next_check = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(d) = current.as_mut() {
            let f = source.next_frame().map_err(|e| media_err(&args.image, e))?;
            let frame = compose(&f.image, model.framebuffer, model.visible, &p);
            match d.show_frame(&frame) {
                Ok(()) => frames += 1,
                Err(e) => {
                    eprintln!("Senden fehlgeschlagen ({e}). Warte auf das Display …");
                    current = None;
                }
            }
            next += f.delay;
            let now = Instant::now();
            if next < now {
                next = now;
            }
            if t_stat.elapsed() >= Duration::from_secs(10) {
                println!(
                    "{:.1} Bilder/s",
                    frames as f64 / t_stat.elapsed().as_secs_f64()
                );
                frames = 0;
                t_stat = Instant::now();
            }
            let wait = next.saturating_duration_since(Instant::now());
            std::thread::sleep(wait);
        } else {
            std::thread::sleep(Duration::from_millis(500));
        }
        if Instant::now() >= next_check {
            next_check = Instant::now() + Duration::from_secs(2);
            let present = device::list()?.into_iter().find(|f| f.key() == key);
            match (present, current.is_some()) {
                (None, true) => {
                    current = None;
                    println!("Display getrennt. Warte auf Wiederanstecken …");
                }
                (Some(f), false) => match connect(&f) {
                    Ok(d) => {
                        current = Some(d);
                        next = Instant::now();
                        println!("Wieder verbunden, spiele weiter.");
                    }
                    Err(e) => eprintln!("Neuverbinden fehlgeschlagen, neuer Versuch in 2 s: {e}"),
                },
                _ => {}
            }
        }
    }
}

/// Zeigt ein Bild dauerhaft. Prüft alle 2 s, ob das Gerät noch da ist, und sendet nach
/// dem Wiederanstecken neu. Beenden mit Strg+C.
fn play(args: PlayArgs) -> AppResult<()> {
    use std::time::Duration;
    if matches!(
        de_media::kind_of(&args.image),
        Some(de_media::MediaKind::Gif | de_media::MediaKind::Video)
    ) {
        return play_animation(args);
    }
    let src = load_image(&args.image)?;
    let p = placement(&args.placement);
    let first = device::select(&args.device)?;
    device::check_consent(&first, args.opts.allow_unverified)?;
    let key = first.key();
    let model = first.model.clone().expect("von select geprüft");
    let frame = compose(&src, model.framebuffer, model.visible, &p);

    let send = |f: &de_devices::usb::Found| -> AppResult<device::RealDisplay> {
        let mut d = device::connect(f)?;
        if let Some(b) = args.brightness {
            d.set_brightness(b)
                .map_err(|e| AppError::Runtime(e.to_string()))?;
        }
        d.show(&frame)
            .map_err(|e| AppError::Runtime(e.to_string()))?;
        Ok(d)
    };
    let mut current = Some(send(&first)?);
    println!(
        "Läuft auf {} {} ({key}). Beenden mit Strg+C.",
        model.vendor, model.name
    );
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let present = device::list()?.into_iter().find(|f| f.key() == key);
        match (present, current.is_some()) {
            (None, true) => {
                current = None;
                println!("Display getrennt. Warte auf Wiederanstecken …");
            }
            (Some(f), false) => match send(&f) {
                Ok(d) => {
                    current = Some(d);
                    println!("Wieder verbunden, Bild erneut gesendet.");
                }
                Err(e) => eprintln!("Neuverbinden fehlgeschlagen, neuer Versuch in 2 s: {e}"),
            },
            _ => {}
        }
    }
}
