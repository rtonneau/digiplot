# Ticket 05: loupe

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] The Loupe is a floating square of about 160 px beside the cursor that flips to stay inside the canvas. It shows the image magnified at factor × the current zoom, centred on the cursor, with the Points, the Calibration crosses and a centre crosshair.
- [ ] It is visible in Calibrate and Pick modes while the cursor is over the canvas. When "Always show" is checked, it is visible in every mode. It is hidden when the cursor leaves the canvas or the row is set to off.
- [ ] A side-panel row "Loupe: off / 2× / 4× / 8×" sets it, 4× by default. The setting isn't saved in the Project.
- [ ] It doesn't intercept pointer events: clicks, drags and wheel act on the canvas below.
- [ ] Any Loupe geometry helper (placement, flip) is a pure function in `view.rs` with unit tests.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/view.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All tests pass, including the new Loupe placement tests in `view.rs`. Running `cargo run -p digiplot` shows the Loupe in Pick mode, following the cursor.

**Notes:**

Reuse the `markers` and `crosses` models already given to `ImageCanvas`. Render them a second time inside the clipped Loupe with the Loupe's own transform.
