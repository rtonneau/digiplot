# Ticket 02: editor-point-snap

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `editor::snap_point(image, at, colour, metric, tolerance, zoom, on, alt) -> PointSnap` (radius `SNAP_RADIUS / zoom`), unchanged position when Snap is off or Alt is held.
- [ ] The Dataset's `colour`, `metric` and `tolerance` are `Option`s: a Dataset with no colour means no snap and no preview; a `None` metric or tolerance falls back to the same defaults Auto-trace uses (`ColourMetric::default()`, `default_tolerance()`).
- [ ] The Pick-mode preview: given Pick mode, an active Dataset, the pointer inside the image, Snap on and Alt not held, returns the snapped position and kind; `None` otherwise or when nothing is near. The Calibration preview behaves as before.
- [ ] A helper for front ends that resolves an `Action::AddPoint { at }` / `Action::MovePoint { to }` position through the snap for the active (or dragged Point's) Dataset, and the in-drag preview position for a moving Point.
- [ ] Pick hint and `SHORTCUT_HELP` mention that Pick clicks and Point drags snap to Marker symbols and curves of the Dataset colour, Alt places freely.
- [ ] Editor tests: snap on/off, Alt, no active Dataset, active Dataset with no colour, Calibrate mode unaffected, and the helper resolving a `MovePoint` target and an in-drag preview position.

**Files to Touch:**
- `crates/digiplot-core/src/editor/mod.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core editor && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
Editor tests pass; clippy and fmt clean.

**Notes:**

Mirror the shape of `snap_calibration` / `snap_preview` / `CalibrationSnap`. The active Dataset's colour, metric and tolerance live on the Dataset in the Figure. Keep the changes in new functions to limit the merge conflict with the `lock-other-datasets-when-editing` session, which also edits this file.
