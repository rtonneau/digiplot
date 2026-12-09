# Ticket 02: editor-point-snap

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot-core editor && cargo clippy --all-targets -- -D warnings && cargo fmt --check`: 129 editor tests passed, clippy (all crates, so desktop/web/mcp still compile) and fmt clean. Also `cargo test --workspace`: all passed (538 core tests). Output: `.scratch/tests/2026-12-09__extend-snapping-to-datapoint-markers/verify.txt`.

## Review Notes

Base commit 0dfa305918da33e5a358197ddbc117083474d676. Only `crates/digiplot-core/src/editor/mod.rs` changed; new functions only (plus the `use` lines and two help texts).
- `editor::snap_point(image, at, colour, metric, tolerance, zoom, on, alt)`: radius `SNAP_RADIUS / zoom`; unchanged when off, Alt, no colour or bad zoom; `None` metric/tolerance fall back to `ColourMetric::default()` / `default_tolerance()`.
- `snap_dataset_point` (Dataset's own colour/metric/tolerance), `point_snap_preview` (Pick mode, inside, Snap on, no Alt, snapped only), `snap_point_action` (resolves `AddPoint` with the active Dataset and `MovePoint` with the dragged Point's Dataset), `moving_point_snapped` (in-drag preview position of a moving Point).
- `PICK_HINT` const added with the snap text (front ends still hold their own literal; tickets 03/04 wire it). Alt line and "Click (Pick)" line of `SHORTCUT_HELP` now mention Pick clicks, Point drags, Marker symbols and curves of the Dataset colour, Alt places freely (array length stays 17).
- Tests cover snap on/off, Alt, zoom radius, no active Dataset, Dataset without colour, defaults fallback, Calibrate unaffected, MovePoint target and in-drag preview.
Review rounds: 0. Gap: no front-end wiring (out of scope).

- Parent acceptance: re-ran the Verification Step (editor tests pass, clippy and fmt clean). Ticket review policy `risk`: additive editor functions, no security/migration/persisted state, verification seen passing, so no independent reviewer; diff inspected by the parent. Accepted. Model: sonnet (requested medium).

## Blockers / Challenges

None (one compile error in a test, struct update on an enum variant, fixed).

## Commits

- f77ccaa feat(editor): snap Pick clicks and Point drags, Pick snap preview and help (ticket 02)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
