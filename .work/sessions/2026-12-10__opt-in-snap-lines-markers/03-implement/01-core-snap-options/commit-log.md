# Ticket 01: core-snap-options

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` in `C:\DEV\RUST\digiplot`: exit 0, no formatting diff, no clippy warning, every test target ok (digiplot-core lib 555 passed, desktop crate 109 passed, the rest ok). The first run failed on one clippy `collapsible_if` in `point_snap::snap_point`; fixed with a let chain and re-run. Output kept in `.scratch/tests/2026-12-10__opt-in-snap-lines-markers/evidence/ticket01-verify.txt`.

Not run (outside this ticket's Verification Step): the wasm node tests (`crates/digiplot-wasm/tests-node`, need `scripts/build-wasm.sh`), Vitest and Playwright. Their Pick-snap test only expects a Marker symbol, which the default options keep.

## Review Notes

Checked each Acceptance Criterion against the code and tests:
- `SnapOptions { grid, lines, markers }` lives in `snap.rs` (default Grid on, Lines off, Markers on), re-exported from `lib.rs`.
- `point_snap::snap_point` takes `SnapOptions` (reads markers and lines only). The mask is now split into `find_symbols` (the detected bodies, size and window-cut rules unchanged) and `nearest_symbol`. With Lines on, all detected symbol pixels (body grown by REGROW) are cleared from the curve mask whether or not Markers is on. Tests: each option alone, both on an empty circle (centre), Lines only on a rim (no snap), Lines only on the connecting line outside the symbol (snaps), a filled symbol on a line.
- `PointSnapKind` gained `Vertical`, `Horizontal`, `Crossing`. Editor `snap_point` tries point_snap (Markers, Lines) then `snap_to_line` with `SNAP_RADIUS / zoom`; Grid needs no colour, `snap_dataset_point` returns no snap for no Dataset. `snap_point`, `snap_dataset_point`, `point_snap_preview`, `snap_point_action`, `moving_point_snapped` take `options` (before `on`, `alt`). Tests: Grid vertical/horizontal/crossing, no colour, no Dataset, order (symbol on a gridline goes to the symbol centre; Lines before Grid).
- `snap_calibration` and `snap_preview` take `options` and snap only when `on && options.grid`; test with Grid off (no snap, detection closure not called).
- `PICK_HINT`, `CALIBRATE_HINT`, `CALIBRATE_PANEL_HINT` and the Click (Pick), Click (Calibrate), Drag a cross help entries name the Snap options; test `the_hints_describe_the_snap_options`.
- Desktop and wasm callers pass `SnapOptions::default()`. Desktop `point_snap_kind` maps the three Grid kinds to 3, 4, 5 (the Slint mark has no drawing for them yet: ticket 2); the wasm scene maps them to "vertical", "horizontal", "crossing" (the canvas already draws those as a circle; ticket 3). The desktop test `a_pick_hover_previews_the_snap_and_the_drag_shows_it` expected a Curve on a 2-pixel line: with the defaults Lines is off, so it now expects the Grid (Horizontal, kind 4) there.
- `snap_to_line` unchanged. No change after review beyond the clippy fix above.

**Parent (acceptance):**
- Base: 03c39550ac6c3848bad7d924557bac44d0af8c5f. Pre-existing changes: only session state under `.work/sessions/2026-12-10__opt-in-snap-lines-markers/`.
- Mode: delegated (gps-implementer, opus, high). Review: independent gps-reviewer (opus, high), because the ticket changes the core public API.
- Review round 1: one finding, P3, `point_snap.rs:111-112`: the `snap_point` doc comment was ungrammatical and had an over-long line. Fixed by the parent (doc wording only). This was the one correction pass.
- Review round 2 (the same reviewer, on the corrected diff): no findings; it confirmed the doc fix was the only change.
- Parent verification: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` exit 0 (core 555 and desktop 109 passed); output in `.scratch/tests/2026-12-10__opt-in-snap-lines-markers/01-parent-verify.txt`.
- Gaps the reviewer noted: wasm node tests and Vitest not run (ticket 03 runs them); the Slint drawing of Point snap kinds 3-5 is deferred to ticket 02.
- Accepted: all Acceptance Criteria met, verification passes, no open findings.

## Blockers / Challenges

None. Notes for the parent: `snap_point` (editor) and `snap_calibration`/`snap_preview` take `options` immediately before `on`; `point_snap::snap_point` takes it last and carries `#[allow(clippy::too_many_arguments)]`, as the editor wrapper already did. Desktop and web Pick now also snap to Grid lines by default (Grid on), which is the specified default; the Slint and canvas marks for the Grid kinds are left to tickets 2 and 3.

## Commits

- 716ac2d feat(snap): Snap options Grid, Lines, Markers in core; Lines skips symbol outlines (ticket 01)

## Time Spent

13m (ticket-start.js to ticket-complete.js)
