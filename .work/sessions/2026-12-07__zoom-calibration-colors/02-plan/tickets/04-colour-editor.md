# Ticket 04: colour-editor

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] The Dataset panel shows the active Dataset's colour with an editor. It has about 16 preset swatches, a `#rrggbb` field (an invalid entry is refused with a status message and leaves the colour unchanged), a row of up to 8 Image colours, and an eyedropper button.
- [ ] Clicking a swatch or an Image colour, or committing a valid hex value, sets the colour through core. The change is undoable, and the canvas and Dataset list update.
- [ ] The eyedropper arms a one-shot click. The next click on the canvas reads that pixel of the source image, sets it as the colour, and returns to the previous mode. Escape cancels it. The mode hint explains it while it is armed.
- [ ] Hex parsing and formatting are unit-tested (in `state.rs` or core).

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All tests pass, including the new hex parse and format tests. Running `cargo run -p digiplot` lets you change a Dataset's colour through all four inputs.

**Notes:**

Slint has no colour-picker widget. Build it from Rectangles in a wrapping layout.
