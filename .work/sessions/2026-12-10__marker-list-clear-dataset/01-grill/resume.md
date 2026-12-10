# Session: marker-list-clear-dataset

**Date:** 2026-12-10T08:34:59.263Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Four related gaps in how a Dataset's Points and Marker symbols are handled:

1. There is no way to delete all Points of a Dataset at once (clear).
2. Snap's Markers option does not snap onto thin open-circle Marker symbols (2 px anti-aliased rings, e.g. the "Exp. data" circles of the user's depth-dose figure) at the Dataset's tolerance (ΔE 15).
3. The user cannot see which Marker symbols digiplot detects.
4. The user cannot add a Marker symbol the detector missed.

## Context & Constraints

- **Current behavior:** `point_snap::snap_point` detects symbols live in a window around the cursor: colour mask, fill enclosed holes, 5 px opening, 8-connected blobs ≤ 40 px. Auto-trace Markers (`trace.rs` `trace_markers`) has its own blob detector. Points are deleted one at a time ("Delete selected Point"). There is no marker list and no Marker mode.
- **Pain point:** reproduced on the user's draft image (894×711, MC Dataset colour #1817fc, ΔE 15). At ΔE 15 the anti-aliased ring has gaps, so `fill_holes` does not fill it and the opening removes the 2 px outline. The result is `PointSnapKind::None`. At ΔE 30 the same ring snaps to its centre.
- **Dependencies:** the Export (WPD JSON subset read by LiterArthur) must not change. Every LiterArthur-facing behaviour stays in `digiplot-core`. The Project format gains one optional Dataset field, and older Projects load unchanged. Desktop (Slint), Web app (TS over `digiplot-wasm`) and MCP (`digiplot-mcp`, headless and live) all get the features.
- **Tech stack:** Rust 2024 workspace (`digiplot-core`, `digiplot` Slint app, `digiplot-mcp`, `digiplot-wasm`), web in Vite + TypeScript (Vitest, Playwright).

## Success Metrics

- Snap with Markers on, at ΔE 15, lands on the centre of a 2 px anti-aliased open ring like the user's. A core regression test reproduces the ring, and the existing point_snap tests still pass.
- "Clear points" asks "Delete all N Points of <Dataset>?", empties the active Dataset in one undo step, and Undo restores every Point (desktop and web). MCP `clear_points` does the same without asking.
- Detect fills the active Dataset's Marker list from the shared detector, within the Auto-trace search area (Crop region, plot frame, Trace zones). Boxed markers and removed positions survive a re-Detect and a save and reopen.
- In Marker mode, dragging a box adds a marker at the centroid of the Dataset-colour pixels in the box (holes filled), or at the box centre if none match. Boxing an already-listed marker selects it instead of adding a duplicate.
- With a Marker list present, Snap's Markers option snaps only onto listed markers. A removed one is never a target and a boxed one always is. Without a list, Snap detects live.
- In the Markers view, rows can be removed, added as Points (selected or all, skipping markers that already have a Point) and selected (pans to the marker). Listed markers are drawn on the canvas, with the selected one emphasised.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm test` and the Playwright suite all pass.

## Architecture & Approach

- **Core detector:** extract one marker detector in `digiplot-core`, used by point snap, Detect and Auto-trace Markers. It closes 1–2 px gaps in an outline (a small morphological closing) before the hole fill, so thin anti-aliased rings become solid bodies. Auto-trace Markers keeps its current semantics (replaces the Points, ignores the list) but uses the shared detector.
- **Model:** each Dataset gets an optional `markers` field (Marker list): detected markers, boxed markers, and removed positions. Absent means no list. Every list change is one undo step through the existing editor and history.
- **Editor operations (core):** clear points, detect markers (rebuild the detected rows, keep boxed rows, drop detections within a symbol size of a removed position), add marker by box (centroid of the matching pixels in the box with holes filled, else the box centre; an existing listed marker inside the box is selected instead), remove marker (records the removed position for detected rows), add markers as Points (selected or all, skipping markers that already have a Point nearby).
- **Snap:** `editor::snap_point` / `snap_dataset_point` use the Dataset's Marker list for the Markers option when it is present (the nearest listed marker within the radius). Otherwise they use live detection. Lines and Grid are unchanged.
- **Desktop UI:** a "Clear points" button with a confirmation under the Points table; a Points | Markers toggle above the table in the Datasets panel; a Markers view with Detect, Add as Points and Remove; selecting a row pans the view; a Marker mode button in the mode bar (drag a box, or click a listed marker to select it); listed markers drawn on the canvas as small squares.
- **Web app:** the same features through `digiplot-wasm` bindings, with the same layout (toggle, buttons, Marker mode, canvas drawing).
- **MCP:** Operations `clear_points`, `detect_markers`, `list_markers`, `add_marker` (box), `remove_marker`, `markers_to_points`, the same headless and live, documented in `docs/mcp.md`.
- **Docs:** glossary entries **Marker list** and **Snap option** (done in the grill), ADR 0013 (the list drives Snap), and user help text where Snap and modes are described.

## Assumptions & Trade-offs

- A Marker list is not refreshed when the Dataset colour or tolerance changes. It goes stale until the user presses Detect again (accepted in ADR 0013 so a reviewed list stays predictable).
- The legend sample (e.g. "Exp. data" circle inside the plot frame) will be detected. The user removes that row; there is no special legend handling.
- MCP Operations never ask for confirmation. Only the UIs confirm Clear points.
- Not doing: template matching / "find similar" from a boxed example, marker shape classification, any Export format change.
- A removed position matches a re-detected marker when the marker's centre is within its own size of that position.

## Open Questions

None. The remaining choices are implementation details: the gap-closing radius, the exact on-disk field names, the duplicate distance for Add as Points, and the canvas marker style.

## Notes

- Root cause of the snap failure was reproduced with a throwaway probe on the user's draft (`%LOCALAPPDATA%\digiplot\drafts\Screenshot 2026-12-08 085824.png-2.digiplot`): marker at about (484.5, 299.5); `MarkerSymbol` at ΔE 30, `None` at ΔE 15.
- User choices: Instances (not shape templates); Clear with confirmation; desktop + web + MCP; list saved per Dataset; row actions Remove, Add as Points, Highlight, Zoom to; new Marker mode; box centre = colour centroid; Snap uses the list when present; re-Detect keeps boxed rows and removals; Points | Markers toggle; Auto-trace shares the detector.
