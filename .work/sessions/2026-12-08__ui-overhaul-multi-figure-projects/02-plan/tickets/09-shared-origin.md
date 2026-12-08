# Ticket 09: shared-origin

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.24)
**Effort:** high

**Acceptance Criteria:**
- [ ] A Figure stores `shared_origin`: off by default, and off when absent from an older file.
- [ ] The Calibration panel has an "X1 = Y1 (shared origin)" checkbox. Turning it on moves Y1 to X1's pixel in one undo step; turning it off keeps the positions.
- [ ] With it on, a Calibration run is three clicks (X1/Y1, X2, Y2), then an Apply of four typed values. The canvas draws one cross, tagged X1/Y1.
- [ ] Dragging the shared cross moves X1 and Y1 together, and their values stay separate.
- [ ] The pixel→value mapping, Rotation correction and Exports are unchanged for the same four points.
- [ ] A core Operation (e.g. `SetSharedOrigin { on }`) exists for ticket 11.

**Files to Touch:**
- `crates/digiplot-core/src/calibration.rs`
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test shared_origin && cargo test
```

Expected:
fmt and clippy are silent. The `shared_origin_*` tests are listed and pass: the core toggle undo step, the state 3-click run, the drag moving both, and an unchanged export. Every `test result:` line reads `ok`.

**Notes:**

The glossary term is Shared origin. `Calibrate` in state.rs drives the run order (X1, X2, Y1, Y2 today); with Shared origin on, the first click sets both the X1 and Y1 pending positions. Axis-detection snapping applies to the shared click as it does to X1.
