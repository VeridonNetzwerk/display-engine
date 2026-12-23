// SPDX-License-Identifier: GPL-3.0-or-later
use de_core::consent::Consent;
use de_core::library::{Fit, Kind, Library};
use de_core::settings::{Language, Settings};
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("de-core-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn settings_default_when_missing_and_roundtrip() {
    let d = dir("settings");
    let l = Settings::load(&d);
    assert!(l.recovered.is_none());
    assert_eq!(l.value.language, Language::De);
    assert!(l.value.close_to_tray);
    let mut s = l.value;
    s.language = Language::En;
    s.display_mut("abc").brightness = 40;
    s.save(&d).unwrap();
    let back = Settings::load(&d).value;
    assert_eq!(back, s);
    assert_eq!(back.display("abc").brightness, 40);
    assert_eq!(back.display("fehlt").rotation, 90);
}

#[test]
fn broken_settings_are_kept_as_backup() {
    let d = dir("kaputt");
    std::fs::write(Settings::file(&d), "das = [ist kaputt").unwrap();
    let l = Settings::load(&d);
    let backup = l.recovered.expect("Sicherung erwartet");
    assert!(backup.exists());
    assert_eq!(l.value, Settings::default());
}

#[test]
fn invalid_rotation_and_brightness_are_corrected() {
    let d = dir("werte");
    std::fs::write(
        Settings::file(&d),
        "[displays.x]\nrotation = 45\nbrightness = 250\n",
    )
    .unwrap();
    let s = Settings::load(&d).value;
    assert_eq!(s.display("x").rotation, 0);
    assert_eq!(s.display("x").brightness, 100);
}

#[test]
fn library_adds_images_once_and_ignores_others() {
    let d = dir("lib");
    let mut lib = Library::default();
    let a = lib.add(&d.join("a.PNG")).unwrap();
    assert_eq!(lib.add(&d.join("a.PNG")), Some(a));
    assert_eq!(lib.add(&d.join("notiz.txt")), None);
    let b = lib.add(&d.join("b.jpg")).unwrap();
    assert_ne!(a, b);
    lib.get_mut(b).unwrap().fit = Fit::Contain;
    lib.save(&d).unwrap();
    let back = Library::load(&d).value;
    assert_eq!(back.items.len(), 2);
    assert_eq!(back.get(b).unwrap().fit, Fit::Contain);
    assert_eq!(back.get(a).unwrap().title(), "a");
}

#[test]
fn library_ids_stay_unique_after_remove_and_reload() {
    let d = dir("ids");
    let mut lib = Library::default();
    let a = lib.add(&d.join("a.png")).unwrap();
    let b = lib.add(&d.join("b.png")).unwrap();
    assert!(lib.remove(b));
    lib.save(&d).unwrap();
    let mut back = Library::load(&d).value;
    let c = back.add(&d.join("c.png")).unwrap();
    assert!(
        c != a && c != b,
        "neue ID {c} darf nicht wiederverwendet werden"
    );
}

#[test]
fn library_add_folder_takes_only_images_sorted() {
    let d = dir("ordner");
    for f in ["z.png", "a.jpeg", "x.txt"] {
        std::fs::write(d.join(f), b"").unwrap();
    }
    let mut lib = Library::default();
    let ids = lib.add_folder(&d).unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(lib.items[0].title(), "a");
}

#[test]
fn library_knows_gif_video_and_slideshow() {
    let d = dir("arten");
    for f in ["a.gif", "b.MP4", "c.png", "x.txt"] {
        std::fs::write(d.join(f), b"").unwrap();
    }
    let mut lib = Library::default();
    let ids = lib.add_folder(&d).unwrap();
    assert_eq!(ids.len(), 3);
    let kinds: Vec<Kind> = lib.items.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, vec![Kind::Gif, Kind::Video, Kind::Image]);
    let s = lib.add_slideshow(&d).unwrap();
    assert_eq!(lib.add_slideshow(&d), Some(s), "gleicher Ordner nur einmal");
    let item = lib.get(s).unwrap();
    assert_eq!(item.kind, Kind::Slideshow);
    assert_eq!(item.interval, 10);
    assert!(Kind::Slideshow.is_animated() && Kind::Gif.is_animated() && !Kind::Image.is_animated());
    assert_eq!(lib.add_slideshow(&d.join("fehlt")), None);

    lib.get_mut(ids[0]).unwrap().foreground = Some(d.join("c.png"));
    lib.get_mut(s).unwrap().interval = 0;
    lib.save(&d).unwrap();
    let back = Library::load(&d).value;
    assert_eq!(back.get(ids[0]).unwrap().foreground, Some(d.join("c.png")));
    assert_eq!(back.get(s).unwrap().interval, 1, "Intervall mindestens 1 s");
    assert_eq!(back.get(ids[1]).unwrap().foreground, None);
}

#[test]
fn library_keeps_web_pages_and_windows() {
    let d = dir("web");
    let mut lib = Library::default();
    let w = lib.add_web("https://example.org/uhr").unwrap();
    assert_eq!(lib.add_web(" https://example.org/uhr "), Some(w));
    assert_eq!(lib.add_web("   "), None);
    let f = lib.add_window("obs64.exe|OBS 30 - Szene").unwrap();
    assert_eq!(lib.get(w).unwrap().kind, Kind::Web);
    assert_eq!(lib.get(w).unwrap().title(), "example.org/uhr");
    let h = lib
        .add_web("file:///C:/Users/Ich/Meine%20Seiten/Wetter%20Uhr.html")
        .unwrap();
    assert_eq!(lib.get(h).unwrap().title(), "Wetter Uhr");
    assert_eq!(lib.get(f).unwrap().kind, Kind::Window);
    assert_eq!(lib.get(f).unwrap().title(), "OBS 30 - Szene");
    let n = lib.add_window("Notepad.exe|").unwrap();
    assert_eq!(lib.get(n).unwrap().title(), "Notepad");
    assert_eq!(lib.get(f).unwrap().rate, 5);
    assert!(Kind::Web.is_animated() && Kind::Window.is_animated());
    lib.get_mut(f).unwrap().rate = 99;
    lib.save(&d).unwrap();
    let back = Library::load(&d).value;
    assert_eq!(
        back.get(w).unwrap().address.as_deref(),
        Some("https://example.org/uhr")
    );
    assert_eq!(back.get(f).unwrap().rate, 30, "höchstens 30 Bilder/s");
}

#[test]
fn old_library_files_still_load() {
    let d = dir("alt");
    std::fs::write(
        d.join("library.toml"),
        "next_id = 2
[[items]]
id = 1
path = 'C:/a.png'
kind = 'image'
fit = 'fill'
zoom = 100
offset = [0, 0]
",
    )
    .unwrap();
    let l = Library::load(&d);
    assert!(l.recovered.is_none());
    assert_eq!(l.value.items[0].interval, 10);
    assert_eq!(l.value.items[0].foreground, None);
    assert_eq!(l.value.items[0].address, None);
    assert_eq!(l.value.items[0].rate, 5);
}

#[test]
fn consent_is_stored_per_key() {
    let d = dir("consent");
    let mut c = Consent::load(&d).value;
    assert!(!c.has("123"));
    c.grant(&d, "123").unwrap();
    assert!(Consent::load(&d).value.has("123"));
}

#[test]
fn themes_are_shown_whole_unless_chosen_otherwise() {
    let d = dir("fit");
    let mut l = Library::default();
    let a = l.add(&d.join("a.detheme")).unwrap();
    let b = l.add(&d.join("b.detheme")).unwrap();
    let img = l.add(&d.join("c.png")).unwrap();
    assert_eq!(l.get(a).unwrap().kind, Kind::Theme);
    assert_eq!(l.get(a).unwrap().fit, Fit::Contain);
    assert_eq!(l.get(img).unwrap().fit, Fit::Fill);
    // Alte Bibliothek: Theme mit „Füllen“, nicht selbst gewählt → wird „Einpassen“.
    l.get_mut(a).unwrap().fit = Fit::Fill;
    // Selbst gewählt bleibt.
    l.get_mut(b).unwrap().fit = Fit::Fill;
    l.get_mut(b).unwrap().fit_chosen = true;
    l.save(&d).unwrap();
    let back = Library::load(&d).value;
    assert_eq!(back.get(a).unwrap().fit, Fit::Contain);
    assert_eq!(back.get(b).unwrap().fit, Fit::Fill);
    assert_eq!(back.get(img).unwrap().fit, Fit::Fill);
}

#[test]
fn pinned_window_survives_saving() {
    use de_core::library::{CursorEdge, Item, Library};
    let mut l = Library::default();
    let id = l.add_window("claude.exe|Claude").unwrap();
    let old = serde_json::to_string(l.get(id).unwrap()).unwrap();
    assert!(!old.contains("pinned") && !old.contains("edge"), "{old}");
    let i = l.get_mut(id).unwrap();
    (i.pinned, i.edge) = (true, CursorEdge::Left);
    i.launch = Some("shell:AppsFolder\\X!Y".into());
    let back: Item = serde_json::from_str(&serde_json::to_string(i).unwrap()).unwrap();
    assert_eq!(&back, i);
    assert!(back.is_docked());
}
