# Session: extend snapping to datapoint markers

**Date:** 2026-12-09T15:16:01.862Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Snap helps only Calibration: Calibration clicks and cross drags land on lines and crossings. Picking Points by hand on a scatter or marker-and-line plot needs a pixel-precise click on the centre of each Marker symbol, and on a line plot on the centre of the stroke. The user wants Snap extended to Points: a Pick click or Point drag moves onto the centre of the nearest Marker symbol of the active Dataset colour, or else onto the centre line of a curve stroke of that colour.

## Context & Constraints

- **Current behavior:** `digiplot-core::snap::snap_to_line` (colour-independent, horizontal/vertical lines and crossings) feeds `editor::snap_calibration` and `editor::snap_preview` (Calibrate mode only, `SNAP_RADIUS` = 8 screen px divided by zoom). The desktop app (`crates/digiplot/src/main.rs`: `snapped_calibration`, `snap_preview`, `ui.set_snap_*`) and the web app (`crates/digiplot-wasm/src/lib.rs` `snapped_calibration`, `snap_preview` scene field; `web/src/canvas.ts` draws `scene.snapPreview`) both use it. In Pick mode, `Action::AddPoint { at }` and `Action::MovePoint { to }` place the Point exactly where the pointer is. One Snap setting (desktop `settings.snap`, web `settings.snap`, View toolbar toggle, Settings entry), on by default; Alt held places freely. Auto-trace Markers (`trace::trace_markers`) finds centroids of 8-connected blobs of the Dataset colour across the whole search area, with no stroke separation.
- **Pain point:** placing Points on Marker symbol centres or stroke centres by hand is slow and imprecise; the existing Snap is invisible in Pick mode.
- **Dependencies:** keep the Calibration Snap unchanged; the export format and the Point model are unchanged (a Point is still a pixel position; LiterArthur interface untouched); no MCP Operation change; Trace zones untouched; old settings files still load (no new setting). Snap logic stays in `digiplot-core` (no UI dependency), shared by the desktop app and the web app through the core editor.
- **Tech stack:** Rust 2024 workspace; `image` RgbaImage in core; Slint 1.19 desktop UI (`crates/digiplot/ui/app.slint`); wasm-bindgen binding (`crates/digiplot-wasm`) under a Vite + TypeScript web page (`web/`, Vitest, Playwright).

## Success Metrics

- In Pick mode with an active Dataset, a click within about 8 screen px of a Marker symbol of the Dataset colour (or anywhere on it) adds the Point at the symbol's centre; filled and open symbols (dot, circle, square, triangle) both work; a symbol crossed by a connecting line or with error bars of the same colour still snaps to the symbol body's centre, not pulled along the strokes.
- With no Marker symbol near, a click near a curve stroke of the Dataset colour lands on the nearest point of the stroke's centre line (perpendicular, any direction); a Marker symbol wins over a curve when both are near; with neither near, the Point stays where clicked.
- Colour matching uses the active Dataset's Auto-trace tolerance and Colour metric; Marker symbols and strokes of other colours never attract the snap.
- Dragging a Point snaps the same way (preview while dragging, final position on release); a hover marker in Pick mode on the canvas and in the Loupe (desktop) and on the web canvas shows where the click will land, distinguishing a Marker symbol centre from a curve.
- The existing Snap toggle covers both modes (off → no Point snap and no preview); Alt held places freely; no active Dataset → no snap; Trace zones are ignored.
- Help texts updated: Snap toggle tooltip (desktop and web), Pick mode hint, Help ▸ Shortcuts (desktop and web), README "Using the app".
- Unit tests in core on synthetic images: filled dot, open circle, square, symbol on a connecting line, symbol with error bars, symbol of another colour (ignored), plain curve (stroke centre, including a steep stretch), empty area (no snap). Editor tests: Alt, toggle off, no active Dataset, drag.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass; web `npm test` passes (and the wasm node tests after `scripts/build-wasm.sh`).

## Architecture & Approach

- **Core (`digiplot-core`)**: a new colour-based point snap (e.g. `snap_point` in a module next to `snap.rs`, reusing `trace`'s colour matching: `ColourMetric`, tolerance). Given the image, a position, a radius in image pixels and the Dataset colour/metric/tolerance, it reads only a window around the position (cheap enough for every pointer move), finds matching pixels, and:
  1. finds Marker symbol bodies: matching pixels with thin strokes removed (e.g. a morphological opening / local thickness test, so lines and error bars thinner than the symbol drop out), connected into blobs of marker size; an open symbol's centre is the centre of its ring (filled hull or bounding centre). The nearest body within the radius (or containing the position) wins → its centre.
  2. otherwise finds the nearest matching stroke pixel within the radius and moves to the centre of the stroke across its thickness at that place (the nearest point on the stroke's centre line).
  3. returns the snapped position and its kind (Marker symbol / curve / none).
- **Editor (`editor/mod.rs`)**: `snap_point(image, at, dataset colour/metric/tolerance, zoom, on, alt) -> PointSnap`, and the Pick-mode preview next to `snap_preview` (Pick mode, active Dataset, inside the image, Snap on, Alt not held). AddPoint and MovePoint (release and in-drag preview) go through it; help strings (`CALIBRATE_HINT`-style Pick hint, Shortcuts entries) updated.
- **Desktop (`main.rs`, `app.slint`)**: wire Pick clicks, Point drags and hover to the editor snap; show the preview marker on the canvas and in the Loupe (reuse the Calibration preview marker with a kind for Marker symbol vs curve); update the toggle tooltip.
- **Web (`digiplot-wasm`, `web/src`)**: same wiring in the binding (scene `snapPreview` also in Pick mode, with its kind); canvas draws it; tooltip and help updated.

## Assumptions & Trade-offs

- Only the active Dataset's colour counts: nothing snaps until the Dataset colour matches the image (the user sets it, e.g. from Image colours); other curves' symbols are never picked by mistake.
- Snap to a curve moves perpendicular to the stroke, so x can shift slightly; acceptable, Alt places freely.
- Separating Marker symbols from strokes is heuristic: a stroke as thick as the symbol, or a symbol smaller than the stroke width, is not separated; the preview shows what will happen and Alt bypasses.
- One Snap toggle for Calibration and Points; no new setting.
- Not done: MCP snap options, Trace zones limiting the snap, snapping in other modes, legend detection.
- No ADR: nothing here is hard to reverse.

## Open Questions

- Exact detection thresholds (stroke-removal width, marker-size bounds, window reach) are implementation choices, tuned with synthetic tests and a real figure.
- Whether the preview marker for a curve snap and a Marker symbol snap should look different beyond a kind flag is a UI detail for implementation.

## Notes

- Glossary: added **Marker symbol**; **Snap** extended to Pick mode.
- The main checkout has an uncommitted change to `crates/digiplot-core/src/editor/mod.rs` from session `2026-12-09__lock-other-datasets-when-editing`; expect a possible merge conflict there.
- Existing code to reuse: `snap.rs` (window, reach constants), `editor::snap_calibration` / `snap_preview` / `SNAP_RADIUS`, `trace::{ColourMetric, delta_e, srgb_to_lab}`, `trace_markers` blob logic.
