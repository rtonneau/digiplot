# Implementation Plan

**Session:** menu-recents-calibration-select-mode
**Date:** 2026-12-07T15:39:34.945Z
**Estimated effort:** 1.5–2 days

## Strategy

Start with the per-user Settings store and Recent Projects: pure logic with unit tests, wired to the existing open and create paths. Next add the menu bar, which needs the recent list, then the Settings dialog on top of both. The Calibration run and Navigate selection are independent canvas and state changes, so they go last: each reworks one slice of `state.rs` with tests, plus its panel and canvas hooks. Every ticket leaves `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` passing. `digiplot-core` is not touched.

## Tickets Overview

- **Ticket 1:** Settings store and Recent Projects: `settings.rs` (serde, `%LOCALAPPDATA%\digiplot\settings.json`, i.e. AppData\Local\digiplot), push on open/create, Loupe defaults applied at launch.
- **Ticket 2:** Menu bar: File (Open image…, Open Project…, Open Recent ▸, Save, Settings… placeholder, Quit), Edit (Undo, Redo), Help (About); Open/Save/About removed from the toolbar.
- **Ticket 3:** Settings dialog: Loupe defaults, default Project folder (skips the second folder dialog), marker size S/M/L on canvas and Loupe, Clear recent list.
- **Ticket 4:** Calibration run: four clicks place pending X1→X2→Y1→Y2, Escape steps back, four value fields with Apply (one undo step), Recalibrate with pre-filled values, values-only Apply; slot buttons and Clear removed.
- **Ticket 5:** Navigate mode selects: click a Point or cross selects it, click on empty canvas deselects, drag pans, Delete and arrow nudge work, nothing is added.

## Sequencing Rationale

The menu's Open Recent and Settings… entries need the store from ticket 1. The Settings dialog (3) needs both the store and its menu entry. Tickets 4 and 5 both edit `Drag::press`/`release` and `escape` in `state.rs`/`main.rs`. Doing them one after the other avoids conflicting edits, and the Calibration run goes first because it is the larger rework of Calibrate-mode state that Navigate's cross selection then reads.

## Risks & Mitigation

- **Risk:** Slint 1.19's `MenuBar` doesn't support a dynamic `for` submenu, or it renders oddly on Windows. → **Mitigation:** check against the Slint 1.19.1 docs and source in the cargo registry before writing it. If dynamic entries fail, fall back to a fixed 10 `MenuItem`s shown with `if`, and check on Windows by running the app.
- **Risk:** a corrupt or missing `settings.json` crashes the app at startup. → **Mitigation:** loading never fails: errors fall back to defaults with a status message, and a test covers garbage input.
- **Risk:** the Calibration run rework breaks undo/redo, cross dragging or the arrow nudge of a cross from the last session. → **Mitigation:** unit-test the run state (place, step back, recalibrate pre-fill, Apply builds four points, values-only Apply). Keep `Drag::MoveCross` and the nudge paths as they are, and run the existing state tests unchanged.
- **Risk:** Navigate selection makes a pan start on a Point feel like a click. → **Mitigation:** reuse the `CLICK_SLOP` click-versus-drag threshold: select at press, and a drag past the slop pans as it does today.

## Assumptions

- No new crates for config paths: the per-user directory is `%LOCALAPPDATA%\digiplot` (AppData\Local\digiplot, not Roaming) on Windows, with `$XDG_CONFIG_HOME` or `~/.config` elsewhere, read from the environment. `serde` and `serde_json` are added to the `digiplot` crate (already workspace-used by core).
- Pending Calibration run positions live only in UI state, and the `project.json` format does not change.
- The GitHub flag is off for this project, so no session branch or PR.
