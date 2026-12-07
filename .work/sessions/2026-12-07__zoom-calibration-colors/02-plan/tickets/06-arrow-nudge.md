# Ticket 06: arrow-nudge

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `History` gets a merging edit, for example `edit_merged(key, f)`. Consecutive edits with the same key replace one undo step instead of pushing new ones. Any other edit, undo or redo, or a call with a different key, ends the run (tests).
- [ ] With a Point selected, the arrow keys move it by 1 screen px (1/zoom image px), and by 10 with Shift, through `move_point`.
- [ ] With a Calibration point selected in Calibrate mode, the arrow keys move its pixel position in the same way, through `set_point` with its value kept. A refused move, such as onto the other point's pixel, shows the message.
- [ ] A run of presses on the same target is one undo step. Changing the selection ends the run.
- [ ] Arrow keys still do nothing harmful when nothing is selected, and they don't steal input from the text fields.

**Files to Touch:**
- `crates/digiplot-core/src/history.rs`
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All tests pass, including the new `history.rs` merge tests. In `cargo run -p digiplot`, arrows nudge the selected Point and one Ctrl+Z undoes the whole run.

**Notes:**

Slint delivers the arrow keys as special text (`Key.LeftArrow` and so on). Map them in the `.slint` key handler to a dedicated callback rather than passing the raw text through.
