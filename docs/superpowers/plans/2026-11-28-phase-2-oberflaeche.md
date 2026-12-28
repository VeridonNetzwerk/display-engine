# Phase 2 – UI: Implementation Plan

**Goal:** Slint window matching the mockup with tray, library, preview, display selection, DE/EN,
and empty and error states. An image is on the display in at most 3 clicks.

**Spec:** docs/design/2026-11-28-display-engine-design.md (sections 3, 4, 5)

## Breakdown

| Crate | New/Changed |
|---|---|
| `de-core` (new) | `paths` (settings directory, `DISPLAY_ENGINE_CONFIG_DIR` for tests), `settings` (language, close-to-tray, per-display rotation/brightness), `library` (entries with path and placement), `consent` (moved out of the CLI). TOML, written atomically. |
| `de-devices` | `procs::vendor_apps_running()` (moved out of the CLI) |
| `de-render` | `preview::preview_image()` (moved out of `window.rs`) |
| `display-engine` | Binary is now called `de` (command line, without admin) |
| `de-ui` (new) | Binary `display-engine` (window + tray). Admin manifest only in the release build; `DE_AS_INVOKER=1` at build time switches it off for measurements. |

## Engine (`de-ui/src/engine.rs`)

Own thread, owns all displays. Generic over `trait Backend { fn scan(); fn open(key) }`,
so that tests can run with virtual displays.

- Commands: `Show { key, frame }`, `Brightness { key, value }`, `Rescan`, `Grant { key }`, `Quit`.
- Events to the UI: `Devices(Vec<DeviceState>)`, `Shown { key }`, `Failed { key, message, detail }`.
- Scan every 2 s. Device that vanished → connection dropped. Device that reappears with the last image →
  reconnect and send image + brightness again.
- Connect only on the first send. Unverified models without consent → `Failed` with a note.
- Virtual display `virtual:<model>` is always in the list.

Tests: Show on virtual; device disappears and comes back → image sent again;
unverified without consent → nothing opened; consent → sent.

## Translations

`de-ui/lang/de.json`, `en.json` (key → text). In Slint: `T.tr("schluessel", T.rev)`.
Test: both files have the same keys; every key from the `.slint` files and from
`t("…")` in the Rust code exists.

## Window

Tabs Library / Editor (Phase 4) / Converter (Phase 5) / Devices; display selection at top right;
gear = settings. Library: filters on the left (search, orientation, only matching), tiles in the
aspect ratio of the display, on the right real preview + cards (fit, zoom, offset, rotation of the
display, brightness) + "Show". Double-click on a tile sends immediately. Empty states: no
images; no display (3 check steps + "Use virtual display"); manufacturer app running.
Errors: plain text + expandable details.

Close → window is released, tray remains. Tray: Open, brightness per display, Quit.

## Wrap-up

Screenshots, measurement (tray alone, window open), `docs/phases/phase-2.md` with test steps.
