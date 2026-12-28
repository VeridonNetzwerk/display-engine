// SPDX-License-Identifier: GPL-3.0-or-later
//! Command line.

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
    /// Lists all known display models with verification status.
    Models {
        /// Output as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Lists connected displays. Reads only, sends nothing.
    Devices {
        /// Output as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Shows an image on a display (directly, without a running program).
    Show(ShowArgs),
    /// Sets the brightness, 0–100 % (directly, without a running program).
    Brightness(BrightnessArgs),
    /// Shows a test image: `lineal` measures the visible edge, `farben` checks colors and rotation.
    Testpattern(TestpatternArgs),
    /// Shows an image permanently and reconnects after unplugging and plugging in.
    Play(PlayArgs),
    /// Measures RAM and CPU while an image is rendered in sync.
    Bench(BenchArgs),
    /// Checks themes (.detheme), packs them and draws them as an image.
    #[command(subcommand)]
    Theme(ThemeCmd),
    /// Shows all sensors of this PC with current value. Reads only.
    Sensors {
        /// Output anew every second (quit with Ctrl+C).
        #[arg(long)]
        watch: bool,
        /// Output as JSON (one line per measurement).
        #[arg(long)]
        json: bool,
    },
    // ---- Commands to the running program (starts it if needed) ----
    /// Running program: all displays, what they show, brightness.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Running program: library with numbers.
    Library {
        #[arg(long)]
        json: bool,
    },
    /// Running program: bring an entry (number, name or file) to a display.
    Put {
        item: String,
        /// Display: number from `de status`, identifier or part of the name. Without: the selected
        /// one.
        #[arg(long)]
        on: Option<String>,
    },
    /// Running program: brightness of a display (0–100 %).
    Light {
        #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
        percent: u8,
        #[arg(long)]
        on: Option<String>,
    },
    /// Running program: list, apply and save profiles.
    #[command(subcommand)]
    Profile(ProfileCmd),
    /// Running program: query or enable/disable autostart with Windows.
    Autostart {
        #[arg(value_enum)]
        state: Option<OnOff>,
    },
    /// Open the window of the running program (starts it if needed).
    Open {
        /// library, editor, converter, devices or settings.
        page: Option<String>,
    },
}

#[derive(Copy, Clone, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

#[derive(clap::Subcommand)]
pub enum ProfileCmd {
    List {
        #[arg(long)]
        json: bool,
    },
    /// Apply profile.
    Apply { name: String },
    /// Save what all displays are currently showing as a profile.
    Save { name: String },
}

/// Target: a virtual display or a real device.
#[derive(clap::Args, Clone)]
#[group(required = true, multiple = false)]
pub struct Target {
    /// Model ID of the virtual display (see `models`).
    #[arg(long = "virtual", value_name = "MODELL")]
    pub model: Option<String>,
    /// Real display: serial number (see `devices`) or `auto`.
    #[arg(long, value_name = "GERÄT", num_args = 0..=1, default_missing_value = "auto")]
    pub device: Option<String>,
}

#[derive(clap::Args, Clone)]
pub struct DeviceOpts {
    /// Describe unverified models anyway (consent is stored per device).
    #[arg(long)]
    pub allow_unverified: bool,
}

#[derive(clap::Args, Clone)]
pub struct VirtualTarget {
    /// Model ID of the virtual display (see `models`).
    #[arg(long = "virtual", value_name = "MODELL")]
    pub model: String,
}

#[derive(clap::Args, Clone)]
pub struct PlacementArgs {
    /// Fit: fill (fill), contain (show in full), stretch (stretch).
    #[arg(long, value_enum, default_value_t = FitArg::Fill)]
    pub fit: FitArg,
    /// Zoom in percent.
    #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u32).range(10..=1000))]
    pub zoom: u32,
    /// Offset in pixels as X,Y (e.g. -20,15).
    #[arg(long, value_parser = parse_offset, default_value = "0,0", allow_hyphen_values = true)]
    pub offset: (i32, i32),
    /// Rotation in degrees: 0, 90, 180 or 270.
    #[arg(long, default_value_t = 0, value_parser = parse_rotation)]
    pub rotate: u32,
}

#[derive(clap::Args)]
pub struct ShowArgs {
    /// Image file (PNG or JPEG).
    pub image: PathBuf,
    #[command(flatten)]
    pub target: Target,
    #[command(flatten)]
    pub device: DeviceOpts,
    #[command(flatten)]
    pub placement: PlacementArgs,
    /// Brightness in percent (without specification it stays as it is on the real display).
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    pub brightness: Option<u8>,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(clap::Args, Clone)]
pub struct OutputArgs {
    /// Saves the image, just as it would go to the display (image memory orientation).
    #[arg(long, value_name = "DATEI")]
    pub save: Option<PathBuf>,
    /// Don't open a preview window (only for the virtual display).
    #[arg(long)]
    pub no_window: bool,
}

#[derive(clap::Args)]
pub struct BrightnessArgs {
    /// Brightness in percent.
    #[arg(value_parser = clap::value_parser!(u8).range(0..=100))]
    pub percent: u8,
    #[command(flatten)]
    pub target: Target,
    #[command(flatten)]
    pub device: DeviceOpts,
}

#[derive(Copy, Clone, ValueEnum)]
pub enum PatternArg {
    /// Colored stripes at the edge of the visible area (pink completely on the outside, white
    /// outside of that).
    Lineal,
    /// Colored corners, arrow pointing up and frame around the visible area.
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
    /// Rotation of the design (only for `farben`).
    #[arg(long, default_value_t = 0, value_parser = parse_rotation)]
    pub rotate: u32,
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(clap::Args)]
pub struct PlayArgs {
    /// Image (PNG, JPEG), animated GIF or video (MP4, MOV, WMV …). GIF and video run in loop.
    pub image: PathBuf,
    /// Real display: serial number (see `devices`) or `auto`.
    #[arg(long, value_name = "GERÄT", default_value = "auto")]
    pub device: String,
    #[command(flatten)]
    pub opts: DeviceOpts,
    #[command(flatten)]
    pub placement: PlacementArgs,
    /// Brightness in percent.
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    pub brightness: Option<u8>,
}

#[derive(clap::Args)]
pub struct BenchArgs {
    /// Image (PNG, JPEG), GIF or video. For GIF and video, the next image is shown on each tick.
    pub image: PathBuf,
    #[command(flatten)]
    pub target: VirtualTarget,
    /// Also measure PNG encoding (as when sending to a real display).
    #[arg(long)]
    pub encode: bool,
    /// Measurement duration in seconds.
    #[arg(long, default_value_t = 60)]
    pub seconds: u64,
    /// Warm-up time in seconds (not measured).
    #[arg(long, default_value_t = 10)]
    pub warmup: u64,
    /// Images per second.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=60))]
    pub fps: u32,
    /// Output as JSON.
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
    /// Checks a theme (file or folder) and reports errors with level number.
    Check { path: std::path::PathBuf },
    /// Packs a theme folder (theme.json + assets/) into a .detheme file.
    Pack {
        dir: std::path::PathBuf,
        out: std::path::PathBuf,
    },
    /// Renders a theme once with the real sensor values of this PC as PNG.
    Render {
        path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        /// English texts (date, numbers).
        #[arg(long)]
        english: bool,
    },
    /// Converts a foreign theme (.turtheme, .data, Turing-theme.yaml, libre-panel-theme.json,
    /// .bezeltheme) to .detheme and shows what was adopted, approximated or lost.
    Import {
        src: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        /// Report in English.
        #[arg(long)]
        english: bool,
        /// Additionally save a preview image with example values.
        #[arg(long)]
        preview: Option<std::path::PathBuf>,
    },
    /// Writes a .detheme as a turing-smart-screen theme (folder with theme.yaml).
    ExportTuring {
        path: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long)]
        english: bool,
    },
}
