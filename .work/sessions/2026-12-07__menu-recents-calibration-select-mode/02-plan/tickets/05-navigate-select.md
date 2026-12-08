# Ticket 05: navigate-select

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] In Navigate mode a left press on a Point (any Dataset) selects it and makes its Dataset active. A press on a Calibration cross selects and highlights that slot. Both start a pan drag (never a move).
- [ ] A click (release within `CLICK_SLOP`) on empty canvas in Navigate mode clears the selected Point (and the selected slot). A drag pans as before.
- [ ] Delete/Backspace removes the selected Point, and the arrow keys nudge the selected Point (or slot), in Navigate mode as in Pick mode.
- [ ] Navigate mode never adds a Point or a Calibration point. The cursor stays the default arrow, and the mode hint says it selects.
- [ ] Unit tests on `Drag::press`/`release` for Navigate: press on a Point → SelectPoint plus a pan drag; press on a cross → SelectSlot; click on empty → Deselect; drag on empty → pan with no action.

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
All pass, including the new Navigate tests.

**Notes:**

Add an `Action::Deselect`. The hit-test should prefer the active Dataset, like `hit_point`. Make sure the delete and nudge code paths aren't gated on `Mode::Pick` (check `escape`, `delete_selected` and `nudge` in `main.rs`).
