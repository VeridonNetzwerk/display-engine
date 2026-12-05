# Phase 0 – Fundament Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein Bild lässt sich per Kommandozeile mit Einpassen/Zoom/Versatz/Drehung auf ein virtuelles Display (Fenster mit Rahmen-Maske) bringen; Geräte-Katalog als Daten; `bench` misst RAM/CPU.

**Architecture:** Cargo-Workspace. `de-devices` (Katalog + `Display`-Trait + virtuelles Display), `de-render` (Compositor auf tiny-skia), `display-engine` (Binary, clap-CLI). Der Compositor arbeitet in der Design-Leinwand (Bildspeicher gedreht um die Nutzer-Drehung) und gibt ein Bild in Bildspeicher-Ausrichtung ab.

**Tech Stack:** Rust 1.100 (MSVC), `serde`+`toml`, `image` (nur png/jpeg), `tiny-skia`, `minifb` (nur Phase-0-Fenster, in Phase 2 durch Slint ersetzt), `clap`, `windows` (Prozess-Messung), `anyhow`/`thiserror`.

**Spec:** `docs/design/2026-11-28-display-engine-design.md`

## Global Constraints

- Lizenz GPL-3.0-or-later, SPDX-Header in jeder `.rs`-Datei.
- Kein Code, der Bytes an echte Geräte schickt (Phase 0 hat nur das virtuelle Display).
- Katalog-Status nur `bestaetigt` | `extern_bestaetigt` | `ungeprueft`; jedes Modell nennt Quellen.
- 9,2" (`1CBE:0092`): Bildspeicher 480×1920 hochkant; verdeckte Spalten 462..480 (Quelle libre-panel, `extern_bestaetigt`, am Gerät noch nachzumessen); JPEG-Breite 464.
- Texte für Nutzer: Deutsch; Code/Bezeichner Englisch.

## Review Focus

- Bild mit anderem Seitenverhältnis als die Leinwand → Füllen schneidet mittig, Einpassen lässt Rand schwarz, nie verzerrt außer bei Strecken. (Task 3 Tests)
- Drehung 90/270 vertauscht Leinwand-Breite/Höhe; Rahmen-Maske dreht mit. (Task 3 Tests)
- Kaputte oder fehlende Bilddatei → klare deutsche Fehlermeldung, Exit-Code ≠ 0, kein Panic. (Task 4 Test)
- Unbekannte Modell-ID → Meldung mit Liste ähnlicher IDs. (Task 4 Test)
- Katalog-Datei mit fehlendem Pflichtfeld → Fehler nennt Datei und Feld. (Task 2 Test)

---

### Task 1: Workspace, Lizenz, git

**Files:** Create `Cargo.toml` (workspace, resolver 3, `[workspace.package] license = "GPL-3.0-or-later"`, edition 2024), `LICENSE` (GPL-3.0-Volltext), `README.md` (kurz, DE), `.gitignore`, `rust-toolchain.toml` (stable), `crates/de-devices`, `crates/de-render`, `crates/display-engine`.

- [ ] `git init`, Branch `main`; `cargo build` grün; Commit.

### Task 2: Geräte-Katalog

**Files:** `crates/de-devices/src/catalog.rs`, `catalog/turzx/*.toml`, Test `crates/de-devices/tests/catalog.rs`

**Interfaces – Produces:**
- `pub struct Model { id: String, vendor: String, name: String, family: Family, usb: Option<UsbId>, framebuffer: Size, visible: Rect, jpeg_width: Option<u32>, status: Status, sources: Vec<String>, notes: Option<String> }`
- `pub enum Family { TurzxUsb, Virtual }`, `pub enum Status { Bestaetigt, ExternBestaetigt, Ungeprueft }`
- `pub struct Catalog { models: Vec<Model> }` mit `Catalog::load_dir(&Path) -> Result<Catalog, CatalogError>`, `Catalog::builtin() -> Catalog` (per `include_str!` eingebettet), `find(&self, id) -> Option<&Model>`, `suggest(&self, id) -> Vec<&str>`.
- `Size {width,height}`, `Rect {x,y,width,height}`, `UsbId {vid: u16, pid: u16}`.

- [ ] Tests: `builtin_has_turzx_92` (framebuffer 480×1920, visible Rect{0,0,462,1920}, jpeg_width 464, status ExternBestaetigt); `missing_field_names_file_and_field` (Fehlertext enthält Dateiname und `framebuffer`); `suggest_finds_close_ids` (`"turzx-9.2"` → enthält `"turzx-9.2-usb"`).
- [ ] TOML-Dateien für die 9,2" und alle Modelle der TurzxOpenSource-Kompatibilitätstabelle (Status `ungeprueft`, Quelle Link); 9,2" mit Quellen TurzxOpenSource + libre-panel.
- [ ] Tests grün, Commit.

### Task 3: Compositor

**Files:** `crates/de-render/src/{lib.rs,layout.rs,compose.rs}`, Tests `crates/de-render/tests/compose.rs`

**Interfaces – Produces:**
- `pub enum Fit { Fill, Contain, Stretch }`, `pub enum Rotation { R0, R90, R180, R270 }`
- `pub struct Placement { fit: Fit, zoom: f32 /*1.0=100%*/, offset: (i32,i32) /*Design-Pixel*/, rotation: Rotation }` + `Default` (Fill, 1.0, (0,0), R0)
- `pub fn design_size(framebuffer: Size, rot: Rotation) -> Size` (bei R90/R270 vertauscht)
- `pub fn visible_in_design(visible: Rect, framebuffer: Size, rot: Rotation) -> Rect`
- `pub fn compose(src: &RgbaImage, model_fb: Size, visible: Rect, p: &Placement) -> RgbaImage` → Bild in **Bildspeicher**-Größe; Bild wird in den sichtbaren Bereich der Design-Leinwand eingepasst, dann auf Bildspeicher-Ausrichtung zurückgedreht. Bilinear über tiny-skia.

Konvention: Drehung R90 = Nutzer dreht das Display im Uhrzeigersinn; Design-Pixel (x,y) ↦ Bildspeicher (y, fb.h-1-x)... genau eine Abbildung festlegen und in `layout.rs` dokumentieren; Tests prüfen sie über Eckpixel.

- [ ] Tests: `fill_crops_center` (rotes 200×100-Bild auf 100×100 → alle Pixel rot); `contain_letterboxes` (200×100 auf 100×100 → Zeile 0 schwarz, Zeile 50 rot); `stretch_fills`; `rotation_swaps_design_size`; `rotation_corner_mapping` (Markierung oben-links im Design landet am erwarteten Bildspeicher-Pixel für alle 4 Drehungen); `zoom_200_shows_center`; `offset_moves_image`; `hidden_strip_stays_black_on_92` (9,2": Spalten 462..480 im Ergebnis schwarz).
- [ ] Tests grün, Commit.

### Task 4: Virtuelles Display und CLI

**Files:** `crates/de-devices/src/{display.rs,virtual_display.rs}`, `crates/display-engine/src/{main.rs,cli.rs,errors.rs}`, `crates/display-engine/src/window.rs`

**Interfaces – Produces:**
- `pub trait Display { fn model(&self) -> &Model; fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError>; fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError>; }`
- `pub struct VirtualDisplay` (hält letzten Frame + Helligkeit, zählt Frames; `last_frame()`), `VirtualDisplay::new(Model)`.
- CLI `display-engine`:
  - `models [--json]` – Tabelle id, Name, Auflösung, Status
  - `show <bild> --virtual <model-id> [--fit fill|contain|stretch] [--zoom 100] [--offset X,Y] [--rotate 0|90|180|270] [--brightness 0-100] [--save out.png] [--no-window]`
  - Fenster (minifb) zeigt Design-Ansicht, verdeckter Bereich dunkelgrau schraffiert, Titel „Virtuelles Display – <Name>“; auf großen Displays skaliert auf ≤ 90 % des Bildschirms.
- Fehler: deutsche Meldungen, Exit 2 bei Bedienfehler, 1 bei Laufzeitfehler.

- [ ] Tests (assert_cmd): `show_missing_file_reports_german_error`; `unknown_model_suggests`; `show_save_writes_framebuffer_png` (9,2" → PNG 480×1920).
- [ ] Manuell: `display-engine show <testbild> --virtual turzx-9.2-usb --rotate 90` öffnet Fenster.
- [ ] Commit.

### Task 5: `bench`

**Files:** `crates/display-engine/src/bench.rs`

**Interfaces – Produces:** `bench --virtual <id> <bild> [--seconds 60] [--warmup 10] [--fps 1]` rendert im Takt ohne Fenster, misst eigenen Prozess über `GetProcessMemoryInfo` (PrivateUsage) und `GetProcessTimes`, gibt Ø/max privaten RAM und CPU-% (Anteil am ganzen PC = CPU-Zeit / (Wandzeit × logische Kerne)) aus; `--json` für Maschinenlesbarkeit.

- [ ] Test: `bench_short_run_outputs_json` (`--seconds 2 --warmup 0 --json` → Felder `private_mb_avg`, `cpu_percent_avg`).
- [ ] Messung 60 s mit Bild auf 9,2" virtuell, Ergebnis in `docs/measurements.md` gegen Ziel „Bild ≤ 35 MB, ≤ 0,2 %“.
- [ ] Commit.

### Task 6: Abschluss Phase 0

- [ ] `cargo clippy --all-targets -- -D warnings`, `cargo test` grün.
- [ ] Screenshots des Fensters (0°/90°, Füllen/Einpassen) nach `docs/screenshots/phase-0/`.
- [ ] `docs/phases/phase-0.md`: was geht, Messwerte, nummerierte Testschritte (nur virtuell; das 9,2" wird in Phase 1 angesprochen).
