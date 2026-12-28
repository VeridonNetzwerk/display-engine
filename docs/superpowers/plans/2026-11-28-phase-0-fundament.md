# Phase 0 – Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An image can be brought onto a virtual display (window with frame mask) via the command line with fit/zoom/offset/rotation; device catalog as data; `bench` measures RAM/CPU.

**Architecture:** Cargo workspace. `de-devices` (catalog + `Display` trait + virtual display), `de-render` (compositor on tiny-skia), `display-engine` (binary, clap CLI). The compositor works in the design canvas (image storage rotated by the user rotation) and outputs an image in image-storage orientation.

**Tech Stack:** Rust 1.100 (MSVC), `serde`+`toml`, `image` (png/jpeg only), `tiny-skia`, `minifb` (Phase-0 window only, replaced by Slint in Phase 2), `clap`, `windows` (process measurement), `anyhow`/`thiserror`.

**Spec:** `docs/design/2026-11-28-display-engine-design.md`

## Global Constraints

- License GPL-3.0-or-later, SPDX header in every `.rs` file.
- No code that sends bytes to real devices (Phase 0 has only the virtual display).
- Catalog status only `bestaetigt` | `extern_bestaetigt` | `ungeprueft`; every model names sources.
- 9.2" (`1CBE:0092`): image storage 480×1920 portrait; hidden columns 462..480 (source libre-panel, `extern_bestaetigt`, still to be measured on the device); JPEG width 464.
- Text for users: German; code/identifiers English.

## Review Focus

- Image with a different aspect ratio than the canvas → Fill crops in the center, Fit leaves the edge black, never distorted except when stretching. (Task 3 Tests)
- Rotation 90/270 swaps canvas width/height; frame mask rotates along. (Task 3 Tests)
- Broken or missing image file → clear German error message, exit code ≠ 0, no panic. (Task 4 Test)
- Unknown model ID → message with list of similar IDs. (Task 4 Test)
- Catalog file with missing required field → error names file and field. (Task 2 Test)

---

### Task 1: Workspace, License, git

**Files:** Create `Cargo.toml` (workspace, resolver 3, `[workspace.package] license = "GPL-3.0-or-later"`, edition 2024), `LICENSE` (full GPL-3.0 text), `README.md` (short, DE), `.gitignore`, `rust-toolchain.toml` (stable), `crates/de-devices`, `crates/de-render`, `crates/display-engine`.

- [ ] `git init`, branch `main`; `cargo build` green; commit.

### Task 2: Device Catalog

**Files:** `crates/de-devices/src/catalog.rs`, `catalog/turzx/*.toml`, test `crates/de-devices/tests/catalog.rs`

**Interfaces – Produces:**
- `pub struct Model { id: String, vendor: String, name: String, family: Family, usb: Option<UsbId>, framebuffer: Size, visible: Rect, jpeg_width: Option<u32>, status: Status, sources: Vec<String>, notes: Option<String> }`
- `pub enum Family { TurzxUsb, Virtual }`, `pub enum Status { Bestaetigt, ExternBestaetigt, Ungeprueft }`
- `pub struct Catalog { models: Vec<Model> }` with `Catalog::load_dir(&Path) -> Result<Catalog, CatalogError>`, `Catalog::builtin() -> Catalog` (embedded via `include_str!`), `find(&self, id) -> Option<&Model>`, `suggest(&self, id) -> Vec<&str>`.
- `Size {width,height}`, `Rect {x,y,width,height}`, `UsbId {vid: u16, pid: u16}`.

- [ ] Tests: `builtin_has_turzx_92` (framebuffer 480×1920, visible Rect{0,0,462,1920}, jpeg_width 464, status ExternBestaetigt); `missing_field_names_file_and_field` (error text contains file name and `framebuffer`); `suggest_finds_close_ids` (`"turzx-9.2"` → contains `"turzx-9.2-usb"`).\n- [ ] TOML files for the 9.2" and all models of the TurzxOpenSource compatibility table (status `ungeprueft`, source link); 9.2" with sources TurzxOpenSource + libre-panel.\n- [ ] Tests green, commit.\n\n### Task 3: Compositor\n\n**Files:** `crates/de-render/src/{lib.rs,layout.rs,compose.rs}`, tests `crates/de-render/tests/compose.rs`\n\n**Interfaces – Produces:**\n- `pub enum Fit { Fill, Contain, Stretch }`, `pub enum Rotation { R0, R90, R180, R270 }`\n- `pub struct Placement { fit: Fit, zoom: f32 /*1.0=100%*/, offset: (i32,i32) /*design pixels*/, rotation: Rotation }` + `Default` (Fill, 1.0, (0,0), R0)\n- `pub fn design_size(framebuffer: Size, rot: Rotation) -> Size` (swapped for R90/R270)\n- `pub fn visible_in_design(visible: Rect, framebuffer: Size, rot: Rotation) -> Rect`\n- `pub fn compose(src: &RgbaImage, model_fb: Size, visible: Rect, p: &Placement) -> RgbaImage` → image in **image memory** size; the image is fitted into the visible area of the design canvas, then rotated back to the image memory orientation. Bilinear via tiny-skia.\n\nConvention: rotation R90 = the user rotates the display clockwise; design pixel (x,y) ↦ image memory (y, fb.h-1-x)... define exactly one mapping and document it in `layout.rs`; tests verify it via corner pixels.

- [ ] Tests: `fill_crops_center` (red 200×100 image onto 100×100 → all pixels red); `contain_letterboxes` (200×100 onto 100×100 → row 0 black, row 50 red); `stretch_fills`; `rotation_swaps_design_size`; `rotation_corner_mapping` (top-left marker in the design lands at the expected image-memory pixel for all 4 rotations); `zoom_200_shows_center`; `offset_moves_image`; `hidden_strip_stays_black_on_92` (9.2": columns 462..480 black in the result).
- [ ] Tests green, commit.

### Task 4: Virtual Display and CLI

**Files:** `crates/de-devices/src/{display.rs,virtual_display.rs}`, `crates/display-engine/src/{main.rs,cli.rs,errors.rs}`, `crates/display-engine/src/window.rs`

**Interfaces – Produces:**
- `pub trait Display { fn model(&self) -> &Model; fn show(&mut self, frame: &RgbaImage) -> Result<(), DisplayError>; fn set_brightness(&mut self, percent: u8) -> Result<(), DisplayError>; }`
- `pub struct VirtualDisplay` (holds last frame + brightness, counts frames; `last_frame()`), `VirtualDisplay::new(Model)`.
- CLI `display-engine`:
  - `models [--json]` – table id, name, resolution, status
  - `show <image> --virtual <model-id> [--fit fill|contain|stretch] [--zoom 100] [--offset X,Y] [--rotate 0|90|180|270] [--brightness 0-100] [--save out.png] [--no-window]`
  - Window (minifb) shows the design view, hidden area hatched dark grey, title "Virtual Display – <Name>"; on large displays scaled to ≤ 90 % of the screen.
- Errors: German messages, exit 2 on usage error, 1 on runtime error.

- [ ] Tests (assert_cmd): `show_missing_file_reports_german_error`; `unknown_model_suggests`; `show_save_writes_framebuffer_png` (9.2" → PNG 480×1920).
- [ ] Manual: `display-engine show <testbild> --virtual turzx-9.2-usb --rotate 90` opens window.
- [ ] Commit.

### Task 5: `bench`

**Files:** `crates/display-engine/src/bench.rs`

**Interfaces – Produces:** `bench --virtual <id> <bild> [--seconds 60] [--warmup 10] [--fps 1]` renders on schedule without a window, measures its own process via `GetProcessMemoryInfo` (PrivateUsage) and `GetProcessTimes`, outputs avg/max private RAM and CPU-% (share of the whole PC = CPU time / (wall time × logical cores)); `--json` for machine readability.

- [ ] Test: `bench_short_run_outputs_json` (`--seconds 2 --warmup 0 --json` → fields `private_mb_avg`, `cpu_percent_avg`).
- [ ] Measurement 60 s with image on 9.2" virtual, result in `docs/measurements.md` against target "image ≤ 35 MB, ≤ 0.2 %".
- [ ] Commit.

### Task 6: Completion of Phase 0

- [ ] `cargo clippy --all-targets -- -D warnings`, `cargo test` green.
- [ ] Screenshots of the window (0°/90°, fill/fit) to `docs/screenshots/phase-0/`.
- [ ] `docs/phases/phase-0.md`: what works, measured values, numbered test steps (virtual only; the 9.2" is addressed in Phase 1).
