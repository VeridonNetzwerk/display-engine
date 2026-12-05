// SPDX-License-Identifier: GPL-3.0-or-later
use de_devices::catalog::Catalog;
use de_devices::display::Display;
use de_devices::transport::FakeTransport;
use de_devices::turzx::TurzxDisplay;
use de_devices::turzx::encode::MAX_PAYLOAD;
use image::{Rgba, RgbaImage};

fn model_92() -> de_devices::catalog::Model {
    Catalog::builtin().find("turzx-9.2-usb").unwrap().clone()
}

/// Befehlsnummer eines gesendeten Pakets (Klartext-Byte 0 nach Entschlüsselung ist nicht
/// nötig: der Fake merkt sich die Befehle beim Senden).
#[test]
fn connect_sends_hello_and_reads_firmware() {
    let fake = FakeTransport::echoing("turzx_0001_0015");
    let d = TurzxDisplay::connect(fake, model_92()).unwrap();
    assert_eq!(d.firmware(), "turzx_0001_0015");
    assert_eq!(d.transport().sent_commands(), vec![10]);
    assert!(
        d.transport().drained() >= 1,
        "IN-Puffer muss vor Hallo geleert werden"
    );
}

#[test]
fn show_sends_rgba_png() {
    let fake = FakeTransport::echoing("turzx_00");
    let mut d = TurzxDisplay::connect(fake, model_92()).unwrap();
    let frame = RgbaImage::from_pixel(480, 1920, Rgba([20, 40, 60, 255]));
    d.show(&frame).unwrap();
    let t = d.transport();
    assert_eq!(t.sent_commands(), vec![10, 102]);
    let payload = t.last_payload();
    let img = image::load_from_memory_with_format(payload, image::ImageFormat::Png).unwrap();
    assert_eq!(
        img.color(),
        image::ColorType::Rgba8,
        "PNG muss Farbtyp 6 (RGBA) sein"
    );
    assert_eq!((img.width(), img.height()), (480, 1920));
    assert_eq!(t.last_length_field(), payload.len() as u32);
}

#[test]
fn noisy_frame_falls_back_to_jpeg_464() {
    let fake = FakeTransport::echoing("turzx_00");
    let mut d = TurzxDisplay::connect(fake, model_92()).unwrap();
    // Pseudozufälliges Rauschen komprimiert als PNG schlecht.
    let mut seed = 0x1234_5678u32;
    let frame = RgbaImage::from_fn(480, 1920, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let b = seed.to_le_bytes();
        Rgba([b[0], b[1], b[2], 255])
    });
    d.show(&frame).unwrap();
    let t = d.transport();
    let cmds = t.sent_commands();
    assert_eq!(
        cmds,
        vec![10, 102, 101],
        "erst durchsichtiges PNG, dann JPEG"
    );
    let overlay = image::load_from_memory(t.payload(1)).unwrap().to_rgba8();
    assert!(
        overlay.pixels().all(|p| p.0[3] == 0),
        "Overlay muss ganz durchsichtig sein"
    );
    let jpeg = t.payload(2);
    assert!(jpeg.len() <= MAX_PAYLOAD);
    let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).unwrap();
    assert_eq!((img.width(), img.height()), (464, 1920));

    // Zweites JPEG: kein erneutes Overlay nötig.
    d.show(&frame).unwrap();
    assert_eq!(d.transport().sent_commands(), vec![10, 102, 101, 101]);
}

#[test]
fn animation_frames_go_as_jpeg_without_png_attempt() {
    let fake = FakeTransport::echoing("turzx_00");
    let mut d = TurzxDisplay::connect(fake, model_92()).unwrap();
    let frame = RgbaImage::from_pixel(480, 1920, Rgba([20, 40, 60, 255]));
    d.show_frame(&frame).unwrap();
    d.show_frame(&frame).unwrap();
    // Einmal Overlay leeren (102, durchsichtig), dann nur noch JPEGs (101).
    assert_eq!(d.transport().sent_commands(), vec![10, 102, 101, 101]);
    let img =
        image::load_from_memory_with_format(d.transport().last_payload(), image::ImageFormat::Jpeg)
            .unwrap();
    assert_eq!((img.width(), img.height()), (464, 1920));
    // Ein Standbild danach geht wieder als PNG, das Overlay ist dann nicht mehr leer.
    d.show(&frame).unwrap();
    d.show_frame(&frame).unwrap();
    assert_eq!(
        d.transport().sent_commands(),
        vec![10, 102, 101, 101, 102, 102, 101]
    );
}

#[test]
fn brightness_sends_14() {
    let fake = FakeTransport::echoing("turzx_00");
    let mut d = TurzxDisplay::connect(fake, model_92()).unwrap();
    d.set_brightness(55).unwrap();
    assert_eq!(d.transport().sent_commands(), vec![10, 14]);
    assert!(d.set_brightness(101).is_err());
    assert_eq!(
        d.transport().sent_commands(),
        vec![10, 14],
        "ungültige Helligkeit wird nicht gesendet"
    );
}

#[test]
fn wrong_size_is_rejected_before_sending() {
    let fake = FakeTransport::echoing("turzx_00");
    let mut d = TurzxDisplay::connect(fake, model_92()).unwrap();
    assert!(d.show(&RgbaImage::new(10, 10)).is_err());
    assert_eq!(d.transport().sent_commands(), vec![10]);
}

#[test]
fn hello_retries_then_fails_on_wrong_echo() {
    let fake = FakeTransport::with_replies(vec![vec![14; 512], vec![14; 512], vec![14; 512]]);
    let err = TurzxDisplay::connect(fake, model_92())
        .err()
        .expect("muss scheitern");
    assert!(
        err.to_string().contains("antwortet nicht wie erwartet"),
        "{err}"
    );
}

#[test]
fn hello_succeeds_after_one_stale_reply() {
    let mut ok = vec![0u8; 512];
    ok[0] = 10;
    ok[8..16].copy_from_slice(b"turzx_00");
    let fake = FakeTransport::with_replies(vec![vec![102; 512], ok]);
    let d = TurzxDisplay::connect(fake, model_92()).unwrap();
    assert_eq!(d.transport().sent_commands(), vec![10, 10]);
}
