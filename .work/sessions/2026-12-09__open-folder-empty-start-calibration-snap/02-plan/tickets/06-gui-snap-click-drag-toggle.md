# Ticket 06: gui-snap-click-drag-toggle

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] `Settings` gains `snap: bool`, default `true` (old files load `true`), saved on change; covered by settings tests.
- [ ] View toolbar has a **Snap** toggle next to the Loupe controls, bound to the setting, with tooltip "Snap Calibration clicks to lines and crossings; hold Alt to place freely".
- [ ] A Calibration click (`place_calibration`, including the Shared-origin X1/Y1 click) snaps through the core snap function: a crossing sets both coordinates, a single line the coordinate it fixes; radius `SNAP_RADIUS` screen pixels converted with the zoom. Alt held or Snap off places exactly where clicked.
- [ ] Dragging a placed Calibration cross (`Drag::MoveCross`) snaps the same way on release.
- [ ] The old axis-tick snap path (`snap_calibration` via `detect_axes`) is replaced for Calibration; unit tests in state.rs cover per-slot snapping (crossing, single line of each orientation, nothing near), Alt and the toggle off.

**Files to Touch:**
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy clean; all workspace tests pass, including the new snap tests in state.rs and settings.rs.

**Notes:**

Current snap: `state::snap_calibration` / `snap_shared_calibration`, `SNAP_RADIUS`, `App::axes()` cache, `App::alt` (set from `drag-end`'s alt flag), `place_calibration` in main.rs. Keep `App::axes()` only if other code still uses it. The state.rs snap function should return both the position and the snap kind, so ticket 07 can reuse it for the preview.
