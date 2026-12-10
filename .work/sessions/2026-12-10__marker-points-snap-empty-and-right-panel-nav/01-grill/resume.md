# Session: marker-points-snap-empty-and-right-panel-nav

**Date:** 2026-12-10T11:27:44.297Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Three problems with picking Points and with the web layout:

1. A Point that sits on a Marker symbol cannot be moved by the user. A drag dropped within the snap radius jumps back to the symbol centre (the square of the snap preview).
2. A Pick click on an empty area, or on a colour far from the Dataset colour, still adds a Point where it lands (or on a Grid line). Nothing should be added there.
3. The web app's right panel stacks every panel at once (Calibration, Datasets, Auto-trace, Trace zone, Figures, Metadata, Shared metadata, Export, Points), which clutters it. The Pick-only Snap options (Markers, Lines) are on the toolbar, away from the Dataset they act on. The web app also has no Eyedropper to take a Dataset colour from the image.

## Context & Constraints

- **Current behavior:**
  - `editor::snap_point` (digiplot-core) tries Markers, then Lines (`point_snap::snap_point`), then Grid (`snap_to_line`). With nothing found, it returns the position unchanged (`PointSnapKind::None`).
  - `snap_point_action` resolves both `Action::AddPoint` and `Action::MovePoint` through it, so a click always adds a Point and a drag re-snaps on release.
  - The desktop (`crates/digiplot/src/main.rs`) and the wasm binding (`crates/digiplot-wasm/src/lib.rs`) both call `snap_point_action`, `moving_point_snapped` and `point_snap_preview`.
  - The web side panel (`web/src/main.ts`) appends all its panels into one `<aside>`; the Calibration panel shows only in Calibrate mode.
  - The desktop has a right side bar (`SideItem` in `ui/app.slint`) with five items: Project, Calibration, Datasets, Metadata, Export. One panel shows at a time. Clicking the active item closes it (`state::side_panel_after_click`), and entering Calibrate mode opens Calibration.
  - The desktop already has an Eyedropper in its Datasets panel.
- **Pain point:**
  - Points cannot be fine-tuned off a symbol centre.
  - Stray clicks add Points that are wrong.
  - The web right panel is hard to read.
- **Dependencies:**
  - The Pick rules stay in digiplot-core, so desktop and web behave the same.
  - MCP Operations (add or move a Point at explicit pixels) are not snapped and stay unchanged.
  - The Export format and the LiterArthur interface are untouched.
  - The Snap settings keep their names and storage. Grid stays a setting, but it no longer applies to Points.
- **Tech stack:** Rust (digiplot-core, Slint desktop, wasm-bindgen binding); TypeScript + Vite web app (Vitest, Playwright).

## Success Metrics

- With Snap on and Alt not held, a Pick click adds a Point only when it snaps to a Marker symbol (Markers on) or a curve (Lines on) of the active Dataset colour. Otherwise no Point is added and no undo step is recorded.
- A refused click puts a status message naming the cause:
  - nothing of the Dataset colour here,
  - Markers and Lines both off: turn one on,
  - the Dataset has no colour: give it one (Eyedropper).
  
  Each message ends with "or hold Alt to place freely". This works in desktop and web.
- Alt held, or Snap off, places a Point anywhere, as before.
- Grid never moves a Point. Grid still snaps Calibration clicks and cross drags.
- Dragging a Point never snaps: the Point stays exactly where it is dropped, and no snap preview shows during the drag. Desktop and web.
- The web app shows a right side bar with Project, Calibration, Datasets, Metadata and Export, one panel at a time:
  - clicking the active item closes the panel,
  - entering Calibrate mode opens Calibration,
  - Project holds Figures and Shared metadata,
  - Datasets holds the list and colour, the Markers and Lines Snap boxes, the Eyedropper, Auto-trace, Trace zone and the Points table,
  - Metadata holds the Figure's own metadata.
- The web toolbar keeps the main Snap switch and Grid only; Grid's tooltip says it is for Calibration.
- The web Eyedropper: when armed, the next click on the image sets the active Dataset colour in one undo step. Esc or Cancel pick disarms it.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, the web `npm test` and the Playwright e2e pass.

## Architecture & Approach

1. **Core (digiplot-core `editor`).**
   - Split Point snapping by intent. A Pick click is resolved by a function that returns either the snapped position or a refusal with its reason. The reasons are: no colour match, Markers and Lines both off, the Dataset has no colour. Snap off or Alt held means place freely.
   - Grid is no longer tried for Points.
   - `MovePoint` is no longer snapped: `moving_point_snapped` and the drag preview return the raw position.
   - `point_snap_preview` keeps showing a marker or curve preview for clicks only.
   - The refusal reason maps to one status text in core, so both front ends show the same words.
   - Update `PICK_HINT`, the docs on `snap_point`, and the tests.
2. **Desktop.** Use the new click result: on a refusal, add nothing and set the status. Drop the snap on Point drags. Update the Grid tooltip and the Settings text to "Calibration only". The layout is otherwise unchanged.
3. **Wasm binding.** Expose the same behaviour: the refusal sets `status()`, drags are unsnapped. Add Eyedropper calls (arm, cancel, whether armed, and a click on the image that sets the active Dataset colour as one undo step), mirroring the desktop's Eyedropper.
4. **Web UI.**
   - Add a side-bar component (testable in Vitest) that shows one panel group at a time, following the desktop's rules.
   - Regroup the existing panels: Figures and Shared metadata go to Project (split `MetadataPanel`). The Markers and Lines boxes move into Datasets, next to a new Eyedropper button. Auto-trace, Trace zone and Points are also in Datasets.
   - Update the e2e tests that expect every panel to be visible at once.

## Assumptions & Trade-offs

- A Point snapped onto a Marker symbol stays an ordinary Point: no stored flag and no separate drawing.
- Dropping Grid for Points removes a way to put Points on grid crossings. Alt still places freely, and the user accepted this.
- Point drags lose snapping entirely, which also allows deliberate fine-tuning. A drag dropped right on another symbol does not snap to it.
- Auto-trace is unchanged. It already places Points only on colour matches.
- MCP Operations are unchanged: an agent gives explicit pixels, and Snap stays a UI behaviour.
- The desktop gets the new Pick rules but no layout change: it already has the side bar and the Eyedropper.
- Not doing: a sixth Points item, moving the marker size setting, or any Export or Project format change.

## Open Questions

None.

## Notes

- The glossary terms Snap and Snap option were updated during the grill (Grid: Calibration only; a click with no colour match adds nothing; dragged Points never snap).
- The session branch is cut from `feat/vercel-analytics`. Its PR #18 is already merged into `origin/main`.
