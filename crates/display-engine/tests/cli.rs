// SPDX-License-Identifier: GPL-3.0-or-later
use assert_cmd::Command;
use image::{Rgba, RgbaImage};
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("de-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn de() -> Command {
    Command::cargo_bin("de").unwrap()
}

#[test]
fn show_missing_file_reports_german_error() {
    let out = de()
        .args([
            "show",
            "gibt-es-nicht.png",
            "--virtual",
            "turzx-9.2-usb",
            "--no-window",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("nicht gefunden"), "{err}");
    assert!(!err.contains("panicked"), "{err}");
}

#[test]
fn show_broken_image_reports_runtime_error() {
    let path = tmp("kaputt.png");
    std::fs::write(&path, b"das ist kein png").unwrap();
    let out = de()
        .args([
            "show",
            path.to_str().unwrap(),
            "--virtual",
            "turzx-9.2-usb",
            "--no-window",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("lässt sich nicht lesen"), "{err}");
}

#[test]
fn unknown_model_suggests() {
    let path = tmp("ok.png");
    RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    let out = de()
        .args([
            "show",
            path.to_str().unwrap(),
            "--virtual",
            "turzx-9.2",
            "--no-window",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("Unbekanntes Modell"), "{err}");
    assert!(err.contains("turzx-9.2-usb"), "{err}");
}

#[test]
fn show_save_writes_framebuffer_png() {
    let src = tmp("quelle.png");
    let dst = tmp("ausgabe.png");
    RgbaImage::from_pixel(1920, 480, Rgba([200, 30, 30, 255]))
        .save(&src)
        .unwrap();
    de().args([
        "show",
        src.to_str().unwrap(),
        "--virtual",
        "turzx-9.2-usb",
        "--rotate",
        "90",
        "--save",
        dst.to_str().unwrap(),
        "--no-window",
    ])
    .assert()
    .success();
    let img = image::open(&dst).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (480, 1920));
    assert_eq!(
        img.get_pixel(479, 100).0[0],
        0,
        "verdeckter Streifen muss schwarz sein"
    );
}

#[test]
fn bad_rotation_is_usage_error() {
    let path = tmp("ok2.png");
    RgbaImage::from_pixel(8, 8, Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    let out = de()
        .args([
            "show",
            path.to_str().unwrap(),
            "--virtual",
            "turzx-9.2-usb",
            "--rotate",
            "45",
            "--no-window",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn models_lists_92_with_status() {
    let out = de().args(["models"]).output().unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("turzx-9.2-usb"));
    assert!(s.contains("extern bestätigt"));
}

#[test]
fn models_json_is_valid() {
    let out = de().args(["models", "--json"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let arr = v.as_array().unwrap();
    assert!(
        arr.iter()
            .any(|m| m["id"] == "turzx-9.2-usb" && m["status"] == "extern_bestaetigt")
    );
}

#[test]
fn bench_short_run_outputs_json() {
    let path = tmp("bench.png");
    RgbaImage::from_pixel(64, 64, Rgba([10, 20, 30, 255]))
        .save(&path)
        .unwrap();
    let out = de()
        .args([
            "bench",
            path.to_str().unwrap(),
            "--virtual",
            "turzx-9.2-usb",
            "--seconds",
            "2",
            "--warmup",
            "0",
            "--fps",
            "2",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["private_mb_avg"].as_f64().unwrap() > 0.0);
    assert!(v["private_mb_max"].as_f64().unwrap() >= v["private_mb_avg"].as_f64().unwrap());
    assert!(v["cpu_percent_avg"].as_f64().unwrap() >= 0.0);
    assert!(v["frames"].as_u64().unwrap() >= 2);
}

#[test]
fn testpattern_ruler_marks_last_visible_column() {
    let out_path = tmp("lineal.png");
    let out = de()
        .args([
            "testpattern",
            "lineal",
            "--virtual",
            "turzx-9.2-usb",
            "--no-window",
            "--save",
        ])
        .arg(&out_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let img = image::open(&out_path).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (480, 1920));
    // Sichtbar sind 462 Spalten: dort endet Pink, dahinter ist es weiß.
    assert_eq!(img.get_pixel(461, 965).0, [255, 0, 255, 255]);
    assert_eq!(img.get_pixel(479, 965).0, [255, 255, 255, 255]);
}

#[test]
fn testpattern_colors_rotated_puts_red_top_left_of_design() {
    let out_path = tmp("farben.png");
    let out = de()
        .args([
            "testpattern",
            "farben",
            "--virtual",
            "turzx-9.2-usb",
            "--rotate",
            "90",
            "--no-window",
            "--save",
        ])
        .arg(&out_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let img = image::open(&out_path).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (480, 1920));
    // Design 1920×480, sichtbar ab Zeile 18; Design (5, 23) → Bildspeicher (479-23, 5).
    assert_eq!(img.get_pixel(456, 5).0, [255, 40, 40, 255]);
}

#[test]
fn show_on_missing_device_fails_clearly_without_sending() {
    let img = tmp("klein.png");
    RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]))
        .save(&img)
        .unwrap();
    let out = de()
        .arg("show")
        .arg(&img)
        .args(["--device", "gibt-es-nicht-0000"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("nicht angeschlossen"), "{err}");
}

#[test]
fn virtual_and_device_together_is_a_usage_error() {
    let out = de()
        .args([
            "brightness",
            "50",
            "--virtual",
            "turzx-9.2-usb",
            "--device",
            "auto",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn devices_json_is_a_list() {
    let out = de().args(["devices", "--json"]).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["devices"].is_array());
    assert!(v["vendor_apps"].is_array());
}
