# Ticket 05: trace-zone-painting

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] A zone tool with Include, Exclude and Eraser brushes and an adjustable radius.
- [ ] Dragging paints one stroke stamp on the active Dataset as one undoable step.
- [ ] The active Dataset's zones show as translucent green (include) and red (exclude) over the image; other Datasets' zones are hidden.
- [ ] Trace uses the painted zones; zones are saved and come back on reopen.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/view.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass; state tests cover a painted stroke becoming a stamp, undo, and Trace honouring it.

**Notes:**

Render the zone overlay by rasterising with the core function from ticket 4 into an image layer, recomputed when stamps change.
