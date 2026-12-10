# Ticket 06: desktop-marker-list

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] The Datasets panel has a Points | Markers toggle above the table. The Markers view lists the active Dataset's markers (#, x, y in data values when calibrated, and detected or boxed), with Detect, Add as Points (selected rows, or all when none are selected) and Remove.
- [ ] Selecting a row pans the view to that marker and emphasises it on the canvas.
- [ ] Listed markers are drawn on the canvas as small squares in the Dataset colour.
- [ ] A Marker button in the mode bar enters `Mode::Marker`. Dragging shows the box, and releasing adds a marker (or selects the existing one). Clicking a listed marker selects its row.
- [ ] Every list change is undoable through the window's Undo and marks the Tab dirty.
- [ ] Unit tests in the desktop crate cover the state and wiring that can be tested without a window (the Markers table rows built from a Figure, the Add-as-Points selection rule), as existing tests do.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass, with no clippy warnings and no fmt diff. A manual check on the user's draft image: Detect lists the open circles, a boxed missed ring is added, and Pick snaps onto the listed rings.

**Notes:**

Follow the Zone mode (drag on the canvas) and Points table code.
