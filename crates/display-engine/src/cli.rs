// SPDX-License-Identifier: GPL-3.0-or-later
//! Kommandozeile.

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "de",
    version,
    about = "Display Engine – ein Programm für kleine USB-Displays im PC",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Listet alle bekannten Display-Modelle mit Prüfstatus.
    Models {
        /// Ausgabe als JSON.
        #[arg(long)]
        json: bool,
    },
    /// Listet angeschlossene Displays. Liest nur, sendet nichts.
    Devices {
        /// Ausgabe als JSON.
        #[arg(long)]
        json: bool,
    },
    /// Zeigt ein Bild auf einem Display (direkt, ohne laufendes Programm).
    Show(ShowArgs),
    /// Stellt die Helligkeit ein, 0–100 % (direkt, ohne laufendes Programm).
    Brightness(BrightnessArgs),
    /// Zeigt ein Testbild: `lineal` misst den sichtbaren Rand, `farben` prüft Farben und Drehung.
    Testpattern(TestpatternArgs),
    /// Zeigt ein Bild dauerhaft und verbindet nach Ab- und Anstecken neu.
    Play(PlayArgs),
    /// Misst RAM und CPU, während ein Bild im Takt gerendert wird.
    Bench(BenchArgs),
    /// Themes (.detheme) prüfen, packen und als Bild zeichnen.
    #[command(subcommand)]
    Theme(ThemeCmd),
    /// Zeigt alle Sensoren dieses PCs mit aktuellem Wert. Liest nur.
    Sensors {
        /// Jede Sekunde neu ausgeben (beenden mit Strg+C).
        #[arg(long)]
        watch: bool,
        /// Ausgabe als JSON (eine Zeile je Messung).
        #[arg(long)]
        json: bool,
    },
    // ---- Befehle an das laufende Programm (startet es bei Bedarf) ----
    /// Laufendes Programm: alle Displays, was sie zeigen, Helligkeit.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Laufendes Programm: Bibliothek mit Nummern.
    Library {
        #[arg(long)]
        json: bool,
    },
    /// Laufendes Programm: Eintrag (Nummer, Name oder Datei) auf ein Display bringen.
    Put {
        item: String,
        /// Display: Nummer aus `de status`, Kennung oder Namensteil. Ohne: das gewählte.
        #[arg(long)]
        on: Option<String>,
    },
    /// Laufendes Programm: Helligkeit eines Displays (0–100 %).
    Light {
        #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
        percent: u8,
        #[arg(long)]
        on: Option<String>,
    },
    /// Laufendes Programm: Playlists auflisten, abspielen und steuern.
    #[command(subcommand)]
    Playlist(PlaylistCmd),
    /// Laufendes Programm: Profile auflisten, anwenden und speichern.
    #[command(subcommand)]
    Profile(ProfileCmd),
    /// Laufendes Programm: Autostart mit Windows abfragen oder ein-/ausschalten.
    Autostart {
        #[arg(value_enum)]
        state: Option<OnOff>,
    },
    /// Fenster des laufenden Programms öffnen (startet es bei Bedarf).
    Open {
        /// bibliothek, editor, konverter, geraete oder einstellungen.
        page: Option<String>,
    },
}

#[derive(Copy, Clone, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

#[derive(clap::Subcommand)]
pub enum PlaylistCmd {
    /// Alle Playlists mit Nummer.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Playlist (Name oder Nummer) auf einem Display abspielen.
    Play {
        name: String,
        #[arg(long)]
        on: Option<String>,
    },
    /// Nächster Eintrag.
    Next {
        #[arg(long)]
        on: Option<String>,
    },
    /// Vorheriger Eintrag.
    Prev {
        #[arg(long)]
        on: Option<String>,
    },
    /// Anhalten (das Bild bleibt stehen).
    Pause {
        #[arg(long)]
        on: Option<String>,
    },
    /// Weiterlaufen lassen.
    Resume {
        #[arg(long)]
        on: Option<String>,
    },
    /// Playlist beenden (das letzte Bild bleibt).
    Stop {
        #[arg(long)]
        on: Option<String>,
    },
}

#[derive(clap::Subcommand)]
pub enum ProfileCmd {
    List {
        #[arg(long)]
        json: bool,
    },
    /// Profil anwenden.
    Apply { name: String },
    /// Was alle Displays gerade zeigen als Profil speichern.
    Save { name: String },
}

/// Ziel: ein virtuelles Display oder ein echtes Gerät.
#[derive(clap::Args, Clone)]
#[group(required = true, multiple = false)]
pub struct Target {
    /// Modell-ID des virtuellen Displays (siehe `models`).
    #[arg(long = "virtual", value_name = "MODELL")]
    pub model: Option<String>,
    /// Echtes Display: Seriennummer (siehe `devices`) oder `auto`.
    #[arg(long, value_name = "GERÄT", num_args = 0..=1, default_missing_value = "auto")]
    pub device: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct DeviceOpts {
    /// Ungeprüfte Modelle trotzdem beschreiben (Zustimmung wird je Gerät gespeichert).
    #[arg(long)]
    pub allow_unverified: bool,
}

#[derive(clap::Args, Clone)]
pub struct VirtualTarget {
    /// Modell-ID des virtuellen Displays (siehe `models`).
    #[arg(long = "virtual", value_name = "MODELL")]
    pub model: String,
}

#[derive(clap::Args, Clone)]
pub struct PlacementArgs {
    /// Einpassen: fill (füllen), contain (ganz zeigen), stretch (strecken).
    #[arg(long, value_enum, default_value_t = FitArg::Fill)]
    pub fit: FitArg,
    /// Zoom in Prozent.
    #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u32).range(10..=1000))]
    pub zoom: u32,
    /// Versatz in Pixeln als X,Y (z. B. -20,15).
    #[arg(long, value_parser = parse_offset, default_value = "0,0", allow_hyphen_values = true)]
    pub offset: (i32, i32),
    /// Drehung in Grad: 0, 90, 180 oder 270.
    #[arg(long, default_value_t = 0, value_parser = parse_rotation)]
    pub rotate: u32,
}

#[derive(clap::Args)]
pub struct ShowArgs {
    /// Bilddatei (PNG oder JPEG).
    pub image: PathBuf,
    #[command(flatten)]
    pub target: Target,
    #[command(flatten)]
    pub device: DeviceOpts,
    #[command(flatten)]
    pub placement: PlacementArgs,
    /// Helligkeit in Prozent (ohne Angabe bleibt sie beim echten Display, wie sie ist).
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    pub brightness: Option<u8>,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(clap::Args, Clone)]
pub struct OutputArgs {
    /// Speichert das Bild, so wie es ans Display ginge (Bildspeicher-Ausrichtung).
    #[arg(long, value_name = "DATEI")]
    pub save: Option<PathBuf>,
    /// Kein Vorschaufenster öffnen (nur beim virtuellen Display).
    #[arg(long)]
    pub no_window: bool,
}

#[derive(clap::Args)]
pub struct BrightnessArgs {
    /// Helligkeit in Prozent.
    #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
    pub percent: u8,
    #[command(flatten)]
    pub target: Target,
    #[command(flatten)]
    pub device: DeviceOpts,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum PatternArg {
    /// Farbige Streifen am Rand des sichtbaren Bereichs (Pink ganz außen, außerhalb weiß).
    Lineal,
    /// Farbige Ecken, Pfeil nach oben und Rahmen um den sichtbaren Bereich.
    Farben,
}

#[derive(clap::Args)]
pub struct TestpatternArgs {
    #[arg(value_enum)]
    pub pattern: PatternArg,
    #[command(flatten)]
    pub target: Target,
    #[command(flatten)]
    pub device: DeviceOpts,
    /// Drehung des Designs (nur für `farben`).
    #[arg(long, default_value_t = 0, value_parser = parse_rotation)]
    pub rotate: u32,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(clap::Args)]
pub struct PlayArgs {
    /// Bild (PNG, JPEG), animiertes GIF oder Video (MP4, MOV, WMV …). GIF und Video laufen in
    /// Schleife.
    pub image: PathBuf,
    /// Echtes Display: Seriennummer (siehe `devices`) oder `auto`.
    #[arg(long, value_name = "GERÄT", default_value = "auto")]
    pub device: String,
    #[command(flatten)]
    pub opts: DeviceOpts,
    #[command(flatten)]
    pub placement: PlacementArgs,
    /// Helligkeit in Prozent.
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    pub brightness: Option<u8>,
}

#[derive(clap::Args)]
pub struct BenchArgs {
    /// Bild (PNG, JPEG), GIF oder Video. Bei GIF und Video kommt je Takt das nächste Bild.
    pub image: PathBuf,
    #[command(flatten)]
    pub target: VirtualTarget,
    /// Auch PNG-Kodierung messen (wie beim Senden an ein echtes Display).
    #[arg(long)]
    pub encode: bool,
    /// Messdauer in Sekunden.
    #[arg(long, default_value_t = 60)]
    pub seconds: u64,
    /// Aufwärmzeit in Sekunden (wird nicht gemessen).
    #[arg(long, default_value_t = 10)]
    pub warmup: u64,
    /// Bilder pro Sekunde.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=60))]
    pub fps: u32,
    /// Ausgabe als JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum FitArg {
    Fill,
    Contain,
    Stretch,
}

fn parse_offset(s: &str) -> Result<(i32, i32), String> {
    let (x, y) = s
        .split_once(',')
        .ok_or_else(|| "Versatz bitte als X,Y angeben, z. B. 10,-5".to_string())?;
    let n = |v: &str| {
        v.trim()
            .parse::<i32>()
            .map_err(|_| format!("„{v}“ ist keine ganze Zahl"))
    };
    Ok((n(x)?, n(y)?))
}

fn parse_rotation(s: &str) -> Result<u32, String> {
    match s.trim() {
        "0" => Ok(0),
        "90" => Ok(90),
        "180" => Ok(180),
        "270" => Ok(270),
        _ => Err("Drehung muss 0, 90, 180 oder 270 sein".into()),
    }
}

#[derive(clap::Subcommand)]
pub enum ThemeCmd {
    /// Prüft ein Theme (Datei oder Ordner) und nennt Fehler mit Ebenennummer.
    Check { path: std::path::PathBuf },
    /// Packt einen Theme-Ordner (theme.json + assets/) zu einer .detheme-Datei.
    Pack {
        dir: std::path::PathBuf,
        out: std::path::PathBuf,
    },
    /// Zeichnet ein Theme einmal mit den echten Sensorwerten dieses PCs als PNG.
    Render {
        path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        /// Englische Texte (Datum, Zahlen).
        #[arg(long)]
        english: bool,
    },
    /// Wandelt ein fremdes Theme (.turtheme, .data, Turing-theme.yaml, libre-panel-theme.json, .bezeltheme) in .detheme um
    /// und zeigt, was übernommen, angenähert oder verloren wurde.
    Import {
        src: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        /// Bericht auf Englisch.
        #[arg(long)]
        english: bool,
        /// Zusätzlich ein Vorschaubild mit Beispielwerten speichern.
        #[arg(long)]
        preview: Option<std::path::PathBuf>,
    },
    /// Schreibt ein .detheme als turing-smart-screen-Theme (Ordner mit theme.yaml).
    ExportTuring {
        path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        english: bool,
    },
}
