# Session: open-folder-empty-start-calibration-snap

**Date:** 2026-12-09T09:06:04.162Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Three GUI improvements requested together:

1. After exporting, the user cannot reach the written files from digiplot: there is no "open folder", and no way to export a Figure to a location and name of their choice.
2. digiplot reopens the last run's tabs at every start; the user wants an empty start by default, with reopening as an opt-in global setting.
3. Calibration points are usually placed on line crossings, gridlines or ticks; placing them precisely by hand is slow. The user wants snapping for Calibration clicks.

## Context & Constraints

- **Current behavior:**
  - Export panel: Export JSON / Export Overlay / Export CSV write `<figure>.json`, `<figure>.csv`, `<figure>.overlay.png` into the Figure's own folder (`s.figure_folder()`), overwriting; Export all… writes every calibrated Figure with Points into a folder picked with an rfd folder dialog. Nothing opens a folder afterwards.
  - Start: `Ctx::start_tabs` (main.rs) always calls `tabs::restore` on `settings.open_tabs` / `active_tab`; `persist_tabs` keeps them in sync with the window.
  - Snap: `state::snap_calibration` / `snap_shared_calibration` already snap a Calibration click to a tick of `axes::detect_axes` (dark, near-neutral axis lines only, within `SNAP_RADIUS` = 8 screen px); X slots move only x, Y slots only y; Alt held on release skips it. No visual feedback, no toggle, light-grey gridlines and line crossings ignored, dragging a placed cross (`Drag::MoveCross`) does not snap.
  - Settings dialog is a flat list (Loupe defaults, default Project folder, marker size, theme, trace defaults). The View toolbar under the menu bar holds the Loupe controls. Help menu: About, Report a bug.
- **Pain point:** exported files must be hunted down in Explorer; every start reopens old work; calibration needs pixel-precise clicks, and the existing snap is invisible and covers only ticks on dark axes.
- **Dependencies:** export format and file names unchanged (LiterArthur importer, ADR 0003); Drafts (ADR 0009) must stay reachable: quitting still asks Save / Keep / Discard and kept Drafts stay in Recent Projects; old `settings.json` files must still load (unknown/missing fields tolerated). Detection logic belongs in `digiplot-core` (no UI dependency).
- **Tech stack:** Rust 2024 workspace, Slint 1.19 UI (`crates/digiplot/ui/app.slint`), rfd dialogs, serde settings in `%LOCALAPPDATA%\digiplot\settings.json`, `image` RgbaImage in core.

## Success Metrics

- Export panel has **Open Figure folder** (always enabled, opens the Figure's folder in Explorer) and **Open export folder** (opens the tab's Export folder, the last folder used by Export all… or Export to…; disabled until one of them ran; per tab, current run only, not saved).
- **Export to…** opens a digiplot dialog for the current Figure: JSON / CSV (with its layout) / Overlay checkboxes, a destination folder with Browse…, an editable base name (default: the Figure's export name) giving `<base>.json`, `<base>.csv`, `<base>.overlay.png`; files that already exist are listed with Overwrite / Cancel before anything is written; afterwards the destination is the tab's Export folder. Written content is identical to the in-Project exports.
- New setting **Reopen last tabs at start** (File ▸ Settings), default off for everyone including old settings files; off → the window starts on one empty Start page; on → today's restore. Open tabs keep being tracked either way.
- Calibration **Snap**: near one horizontal/vertical line of any non-background colour (tick, light-grey gridline, axis, frame line) the click lands on the line's centre; near a crossing of two lines it lands on the crossing (both coordinates). Unit tests in core on synthetic images cover lines, light-grey gridlines, crossings, dashed lines and no-line areas.
- In Calibrate mode a hover marker (canvas and Loupe) shows where the click will land and visibly jumps to a crossing when near one; dragging a placed Calibration cross snaps the same way; Alt held places freely.
- **Snap** toggle on the View toolbar next to Loupe, on by default, saved in Settings; off → no snap, no preview.
- Users learn it from: toggle tooltip, status line on entering Calibrate mode, Calibration panel hint (mention Alt), a new **Help ▸ Shortcuts** dialog, and the README "Using the app" section.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.

## Architecture & Approach

- **Core (`digiplot-core`)**: a line/crossing snap function next to `axes.rs` (e.g. `snap.rs`): given the image, a pixel position and a radius in image pixels, find nearby horizontal and vertical line candidates (pixels differing from the local background, runs long enough to be straight lines, small gaps bridged for dashed lines, line centre across its thickness), and return the snapped position plus what it snapped to (none / vertical line / horizontal line / crossing) so the UI can draw it. It replaces the axis-tick snap in the GUI's Calibration path; `detect_axes` stays for MCP and Auto-trace.
- **GUI state (`state.rs`)**: `snap_calibration` uses the new core function per slot (crossing → both coordinates; single line → the coordinate it fixes), honouring the Snap setting and Alt. Applied on click (`place_calibration`), on hover in Calibrate mode (preview marker) and on `Drag::MoveCross` release/preview.
- **Settings (`settings.rs`)**: `reopen_tabs: bool` (default false) and `snap: bool` (default true), serde-defaulted so old files load; `start_tabs` restores only when `reopen_tabs` is on.
- **UI (`app.slint`, `main.rs`)**: View toolbar Snap toggle with tooltip; snap preview marker on canvas and in the Loupe; Settings dialog checkbox; Export panel buttons Open Figure folder / Open export folder / Export to…; Export to… dialog (formats, CSV layout, folder + Browse…, base name, overwrite confirmation); Help ▸ Shortcuts dialog. Folder opening via the OS (Explorer on Windows; `xdg-open`/`open` elsewhere).
- **Export to… writing**: reuse core export functions (`save_export`-equivalent with a chosen base name, `export_csv`, overlay rendering) so content matches the in-Project exports; clash check before writing.

## Assumptions & Trade-offs

- Only horizontal and vertical lines snap; diagonal lines (rotated scans) are out of scope.
- The Export folder is not saved in the Project or Settings: it lasts for the tab in the current run.
- No new MCP tools or options: agents keep `detect_axes` and the Agent view.
- Reopen off for existing users too: a deliberate behaviour change requested by the user; nothing is lost because Drafts stay in Recent Projects.
- Alt stays the "place freely" key (Ctrl was considered and dropped).
- A locally flat stretch of a coloured curve may count as a line near the cursor; acceptable because the preview shows it and Alt bypasses.
- No ADR: none of these decisions is hard to reverse.

## Open Questions

- Exact detection thresholds (minimum run length, background-difference threshold, gap bridging) are implementation choices, tuned with synthetic tests and a real figure.
- How Slint delivers the Alt state during hover (pointer-move events vs. key events) is an implementation detail for the preview.

## Notes

- Glossary terms added: **Snap**, **Export folder**.
- Existing snap code: `state::snap_calibration`, `state::snap_shared_calibration`, `SNAP_RADIUS`, `App::axes()` cache in main.rs.
- Export panel UI: app.slint around the "Export" GroupBox (side-panel 4); export handlers in main.rs `export_json` / `export_csv` / `export_overlay` / `export_all`.
- Start restore: `Ctx::start_tabs` in main.rs, `tabs::restore` in tabs.rs.
