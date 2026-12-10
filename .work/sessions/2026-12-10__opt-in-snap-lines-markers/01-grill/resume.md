# Session: opt-in-snap-lines-markers

**Date:** 2026-12-10T07:38:15.103Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Snap is one on/off switch. In Pick mode it always tries the Marker symbol centre and then the curve stroke centre line. In Calibrate mode it always snaps to grid lines (axes, ticks, gridlines, crossings). The user cannot snap Points to Marker symbols without also snapping to curve lines. An empty circle's rim also pulls a click onto the outline. The user wants opt-in Snap options: Grid, Lines and Markers, each turned on separately under the Snap switch.

## Context & Constraints

- **Current behavior:** (after PR #15, session `2026-12-09__extend-snapping-to-datapoint-markers`.) `digiplot-core::snap::snap_to_line` is colour-independent and finds horizontal and vertical lines and their crossings. It feeds `editor::snap_calibration` and `snap_preview`, which work in Calibrate mode only. `digiplot-core::point_snap::snap_point` (Dataset colour) returns `MarkerSymbol`, else `Curve`, else `None`. It feeds `editor::snap_point`, `snap_dataset_point`, `point_snap_preview`, `snap_point_action` and `moving_point_snapped`, which work in Pick mode. One `on: bool` (the Snap setting) gates both modes. Desktop: `settings.snap` in `crates/digiplot/src/settings.rs`, a View toolbar `snap-toggle` and its tooltip in `app.slint`, wired in `main.rs`. Web: `settings.snap` in `web/src/settings.ts`, a toolbar checkbox and a Settings row in `web/src/main.ts` and `settings.ts`, and `setSnap` in `crates/digiplot-wasm/src/lib.rs`. Alt held places freely. With no active Dataset, or one without a colour, Points do not snap.
- **Pain point:** Points cannot snap to Marker symbols alone. Curve snap is always on with Snap, and an empty circle's outline counts as a curve stroke. Grid lines cannot be turned off for Calibration without turning off Point snap too.
- **Dependencies:** keep the export format, the Point model, the LiterArthur interface, MCP Operations and Trace zones unchanged. Old settings files must still load, with `snap` kept as the main switch. Snap logic stays in `digiplot-core`, shared by the desktop app and the web app through the core editor.
- **Tech stack:** Rust 2024 workspace; `image` RgbaImage in core; Slint 1.19 desktop UI (`crates/digiplot/ui/app.slint`); wasm-bindgen binding (`crates/digiplot-wasm`) under a Vite + TypeScript web page (`web/`, Vitest, Playwright).

## Success Metrics

- The Snap switch stays the main switch (Alt still places freely). Beside it are three Snap options, each a checkbox on the View toolbar and in Settings, on the desktop and the web: **Grid** (default on), **Lines** (default off) and **Markers** (default on). Snap off means nothing snaps, whatever the options.
- Calibrate mode: clicks and cross drags snap to lines and crossings only when Snap and Grid are on. Lines and Markers never affect Calibration.
- Pick mode (click, Point drag and hover preview): the order is Markers, then Lines, then Grid. The first enabled option with a target within the radius wins. Markers moves to the Marker symbol centre. Lines moves to the curve stroke centre line. Grid moves to a vertical line (x only), a horizontal line (y only) or a crossing (both). With none near, the Point stays where clicked.
- With Markers on and Lines off, a click away from any Marker symbol does not fall back to the curve.
- With Lines on and Markers off, a click on or near an empty circle (or another detected Marker symbol) does not snap to its outline. A connecting line of the Dataset colour outside the symbol still snaps.
- With Markers and Lines both on, an empty circle snaps to its centre, as today.
- Settings migration: an older desktop or web settings file keeps its `snap` value as the main switch and loads with Grid on, Lines off, Markers on. The new options are saved and reloaded.
- The Pick-mode preview marker (canvas, desktop Loupe, web canvas) also shows Grid snaps.
- Help texts are updated: the Snap tooltip (desktop and web), `PICK_HINT`, `CALIBRATE_HINT`, Help ▸ Shortcuts where it mentions Snap, the README "Using the app", and the glossary **Snap** entry.
- Tests: core tests for each option alone and in combination, the priority order, the empty circle with Lines only (no rim snap; connecting line still snaps), Grid snapping of Points (vertical, horizontal, crossing), and Calibration with Grid off. Settings migration tests on desktop and web. Binding node tests and web unit tests updated.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass; web `npm test` passes, and so do the wasm node tests after `scripts/build-wasm.sh`.

## Architecture & Approach

- **Core (`digiplot-core`)**:
  - A small `SnapOptions { grid, lines, markers }` value with a `Default` (Grid on, Lines off, Markers on), passed with the Snap `on` flag.
  - `point_snap::snap_point` takes which of Markers and Lines to try. With Lines on, the curve search ignores matching pixels that belong to a detected Marker symbol, its filled body grown by the regrow margin. This works whether or not Markers is on, so an outline is never taken for a curve.
  - A new `PointSnapKind` (or an equivalent) carries the Grid results: vertical, horizontal and crossing. The editor's Pick-mode functions (`snap_point`, `snap_dataset_point`, `point_snap_preview`, `snap_point_action`, `moving_point_snapped`) apply Markers, then Lines (through `point_snap`), then Grid (through `snap_to_line` with `SNAP_RADIUS / zoom`). Grid needs an active Dataset but not a Dataset colour, while Markers and Lines need the colour.
  - `snap_calibration` and `snap_preview` use `on && grid`.
- **Desktop (`settings.rs`, `main.rs`, `app.slint`)**: new settings fields `snap_grid`, `snap_lines` and `snap_markers` with serde defaults (true, false, true). Three checkboxes go next to the Snap toggle on the View toolbar and in Settings. The tooltip is updated. The new options are passed to the editor calls. The preview marker shows the Grid kinds.
- **Web (`digiplot-wasm`, `web/src`)**: the binding gets `setSnapOptions(grid, lines, markers)` next to `setSnap`. The scene's `snapPreview` carries the new kinds. Three checkboxes go next to Snap on the toolbar and in the Settings dialog. `settings.ts` gets the fields, with defaults and loading of old files. The canvas draws the new kinds.

## Assumptions & Trade-offs

- With Lines off by default, users lose today's automatic curve snap for Points until they turn Lines on. This is the user's choice.
- Grid now pulls Points onto axes and gridlines when no Marker symbol is near (Grid default on), a new behaviour in Pick mode. Alt or Grid off avoids it.
- Skipping symbol outlines relies on the same heuristic symbol detection as Markers. An outline that is not detected as a symbol (a gap in it, a symbol over `MAX_SYMBOL_SIZE`) can still attract Lines.
- Not done: MCP snap options, per-Dataset or per-Figure snap options, other modes, Trace zones limiting the snap.
- No ADR: the options are settings, easy to change later.

## Open Questions

- None for the user. The exact symbol-exclusion margin and how the preview marker looks for Grid snaps in Pick mode are implementation details.

## Notes

- Local `main` was behind origin at the start; it was fast-forwarded to `bc4aa1c` (PR #15, Point snap) before the grill continued.
- Glossary: update **Snap** to describe the main switch and the three **Snap options**, and add **Snap option** (Grid, Lines, Markers).
- Existing code to reuse: `snap.rs` (`snap_to_line`, `SnapKind`), `point_snap.rs` (symbol bodies, curve centre line), `editor/mod.rs` (`SNAP_RADIUS`, the snap and preview functions and their tests), the existing Snap toggle and tooltip wiring on desktop and web.
