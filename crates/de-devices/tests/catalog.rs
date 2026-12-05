// SPDX-License-Identifier: GPL-3.0-or-later
use de_devices::catalog::{Catalog, Rect, Size, Status};
use std::path::PathBuf;

fn catalog_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog")
}

#[test]
fn builtin_has_turzx_92() {
    let cat = Catalog::builtin();
    let m = cat.find("turzx-9.2-usb").expect("9,2\" fehlt im Katalog");
    assert_eq!(
        m.framebuffer,
        Size {
            width: 480,
            height: 1920
        }
    );
    assert_eq!(
        m.visible,
        Rect {
            x: 0,
            y: 0,
            width: 464,
            height: 1920
        }
    );
    assert_eq!(m.jpeg_width, Some(464));
    assert_eq!(m.status, Status::ExternBestaetigt);
    let usb = m.usb.expect("USB-ID fehlt");
    assert_eq!((usb.vid, usb.pid), (0x1CBE, 0x0092));
    assert!(!m.sources.is_empty());
}

#[test]
fn builtin_matches_catalog_dir() {
    let from_dir = Catalog::load_dir(&catalog_dir()).expect("Katalog-Ordner lädt");
    let builtin = Catalog::builtin();
    let mut a: Vec<_> = from_dir.models().iter().map(|m| m.id.clone()).collect();
    let mut b: Vec<_> = builtin.models().iter().map(|m| m.id.clone()).collect();
    a.sort();
    b.sort();
    assert_eq!(a, b, "builtin.rs und catalog/ stimmen nicht überein");
}

#[test]
fn visible_defaults_to_full_framebuffer() {
    let cat = Catalog::builtin();
    let m = cat.find("turzx-12.3-usb").unwrap();
    assert_eq!(
        m.visible,
        Rect {
            x: 0,
            y: 0,
            width: m.framebuffer.width,
            height: m.framebuffer.height
        }
    );
}

#[test]
fn ids_are_unique_and_every_model_has_sources() {
    let cat = Catalog::builtin();
    let mut ids: Vec<_> = cat.models().iter().map(|m| &m.id).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n);
    assert!(cat.models().iter().all(|m| !m.sources.is_empty()));
}

#[test]
fn missing_field_names_file_and_field() {
    let dir = std::env::temp_dir().join(format!("de-cat-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kaputt.toml"),
        "id = \"x\"\nvendor = \"v\"\nname = \"n\"\nfamily = \"turzx_usb\"\nstatus = \"ungeprueft\"\nsources = [\"s\"]\n",
    )
    .unwrap();
    let err = Catalog::load_dir(&dir).unwrap_err().to_string();
    std::fs::remove_dir_all(&dir).ok();
    assert!(err.contains("kaputt.toml"), "{err}");
    assert!(err.contains("framebuffer"), "{err}");
}

#[test]
fn visible_outside_framebuffer_is_rejected() {
    let dir = std::env::temp_dir().join(format!("de-cat-test2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("zu-gross.toml"),
        "id = \"x\"\nvendor = \"v\"\nname = \"n\"\nfamily = \"turzx_usb\"\nstatus = \"ungeprueft\"\nsources = [\"s\"]\n[framebuffer]\nwidth = 100\nheight = 100\n[visible]\nx = 0\ny = 0\nwidth = 101\nheight = 100\n",
    )
    .unwrap();
    let err = Catalog::load_dir(&dir).unwrap_err().to_string();
    std::fs::remove_dir_all(&dir).ok();
    assert!(err.contains("zu-gross.toml"), "{err}");
}

#[test]
fn suggest_finds_close_ids() {
    let cat = Catalog::builtin();
    assert!(cat.suggest("turzx-9.2").contains(&"turzx-9.2-usb"));
    assert!(cat.suggest("9.2").contains(&"turzx-9.2-usb"));
}

#[test]
fn serial_models_match_by_serial_number() {
    let cat = Catalog::builtin();
    let id = |v, p, s: Option<&str>| cat.match_usb(v, p, s).map(|m| m.id.clone());
    // Rev. A und B teilen sich VID/PID; nur die Seriennummer unterscheidet sie.
    assert_eq!(
        id(0x1A86, 0x5722, Some("USB35INCHIPSV2")).as_deref(),
        Some("turing-3.5-rev-a")
    );
    assert_eq!(
        id(0x1A86, 0x5722, Some("2017-2-25")).as_deref(),
        Some("xuanfang-3.5-rev-b")
    );
    assert_eq!(id(0x1A86, 0x5722, Some("1234")), None);
    assert_eq!(id(0x1A86, 0x5722, None), None);
    assert_eq!(
        id(0x1A86, 0xFE0C, Some("AB12CD")).as_deref(),
        Some("weact-3.5-a")
    );
    assert_eq!(
        id(0x1A86, 0xFE0C, Some("AD0001")).as_deref(),
        Some("weact-0.96-b")
    );
    // Rev. C nur an der Seriennummer, ganz gleich welche VID/PID.
    assert_eq!(
        id(0x1234, 0x5678, Some("USB7INCH")).as_deref(),
        Some("turing-5-rev-c")
    );
    assert_eq!(id(0x454D, 0x4E41, None).as_deref(), Some("kipye-3.5-rev-d"));
    // TURZX bleibt unverändert.
    assert_eq!(
        id(0x1CBE, 0x0092, Some("x")).as_deref(),
        Some("turzx-9.2-usb")
    );
    let m = cat.find("weact-0.96-b").unwrap();
    assert!(m.family.is_serial());
    assert_eq!(m.status, Status::Ungeprueft);
}
