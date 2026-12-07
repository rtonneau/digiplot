# Ticket 04: core-overlay

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `render_overlay(&Project) -> RgbaImage` draws the Crop region (else the full image), the 4 Calibration points as crosses labelled X1/X2/Y1/Y2 with their values, each Dataset's Points as markers joined by a polyline in x order, in a per-Dataset colour, and a legend of Dataset names
- [ ] `save_overlay` writes `<slug>.overlay.png` in the Project folder; rendering is deterministic (same bytes twice)
- [ ] Unit tests check the output size equals the Crop region and that marker pixels carry the Dataset colour

**Files to Touch:**
- `crates/digiplot-core/Cargo.toml`
- `crates/digiplot-core/src/overlay.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core
```

Expected:
all tests pass; a sample overlay written under `.scratch/tests/2026-12-07__standalone-mvp/` looks right when opened.

**Notes:**

Use `imageproc` for lines and shapes if it fits the edition and the licence, and `font8x8` (public domain) scaled up for text. A palette of about 8 distinct colours, cycled.
