# Ticket 04: calibration-run

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `state::Calibrate` models a Calibration run: pending positions placed in X1, X2, Y1, Y2 order, four value texts, and whether a run is active.
- [ ] In Calibrate mode with no Calibration points, a run is active. Each click places the next pending cross (drawn as pending), and after the 4th click further clicks do nothing. Escape removes the last pending cross. Undo/redo during a run drops it.
- [ ] After the 4th click the panel focuses the X1 value field, and Enter/Tab moves X1 → X2 → Y1 → Y2. Enter on Y2 (or the Apply button) sets all four Calibration points in one `edit` (one undo step). An invalid result (bad value, X1 = X2, log of ≤0, incomplete) shows the error and keeps the run.
- [ ] With Calibration points present and no run active, clicks on the image do nothing in Calibrate mode, and a cross drag moves that point as before. Recalibrate starts a run with the four value fields pre-filled from the current values, and the old crosses stay visible until Apply.
- [ ] With no run, the value fields show the current values. Apply with edited values changes only the values at the current positions (one undo step). A partial Calibration (1–3 points) says "incomplete: Recalibrate".
- [ ] The X1/X2/Y1/Y2 slot buttons and the Clear button are removed from the panel. The status texts and the mode hint describe the new flow.
- [ ] Unit tests: place order, step back, no 5th place, Apply builds four points, Recalibrate pre-fill, values-only Apply, invalid Apply keeps the run.

**Files to Touch:**
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass, including the new Calibration run tests. The existing cross-drag and nudge tests still pass.

**Notes:**

`Scene::placing` becomes "a run is active and has fewer than 4 pending". While it is true, crosses are not hit-tested, as now. Apply builds a fresh `Calibration` clone, so a failing `set_point` midway leaves the Project untouched (`edit` takes a closure that can fail). The arrow nudge of a selected cross keeps working outside a run. Read `docs/literarthur-interface.md` to confirm that nothing in the Export changes.
