# Ticket 07: snap-hover-preview

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] A pure function in state.rs decides the preview: given mode, next slot (or a cross being dragged), pointer position, Snap setting, Alt and the snap result, it returns no marker or a marker position with its kind (line or crossing); unit tests cover Snap off, Alt held, outside the image, nothing near, a line and a crossing.
- [ ] In Calibrate mode, while hovering with a next slot to place or while dragging a cross, the marker shows on the canvas and in the Loupe, with a distinct look on a crossing, and visibly jumps onto a crossing when near one.
- [ ] The preview follows Alt during hover (tracked from canvas key press/release events if pointer moves carry no modifiers); if Slint makes this impossible, the report says so and the preview ignores Alt while the click still honours it.
- [ ] Manual check on a real figure (an image with light-grey gridlines, e.g. one from the repo's test assets or a LiterArthur page PNG): run the app, enter Calibrate mode, hover over a gridline crossing and an axis tick, and record in the report what the preview did (screenshot in the scratch dir's evidence/).

**Files to Touch:**
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/view.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy clean; all workspace tests pass, including the preview-decision tests; the manual check is recorded in the ticket report.

**Notes:**

Hover enters through `pointer_moved` in main.rs. Loupe drawing mirrors the canvas (see CalCross and the loupe mapping functions in app.slint). Keep detection cost per move to ticket 05's window.
