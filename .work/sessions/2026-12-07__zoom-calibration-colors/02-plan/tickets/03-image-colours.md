# Ticket 03: image-colours

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] A core function `image_colours(image, crop: Option<CropRegion>) -> Vec<[u8; 3]>` returns at most 8 distinct colours. Pixels with low saturation or near-black/near-white are skipped, near-duplicate bins are merged, and the result is ranked by pixel count. It is deterministic.
- [ ] Large images are subsampled, so at most about 250k pixels are read.
- [ ] Tests on a synthetic image (white background, black axes, red and blue curves with anti-aliased edges): it returns red and blue in order of area, no grey or black, and no near-duplicates. Restricting to a Crop region that holds only blue returns only blue.
- [ ] A core helper picks the starting colour of a new Dataset: the first Image colour not used by another Dataset (within a small distance), falling back to the unused palette colour. The UI's add-Dataset path uses it.

**Files to Touch:**
- `crates/digiplot-core/src/colours.rs` (new)
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot/src/main.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All tests pass, including the new `colours` tests.

**Notes:**

Compute the Image colours in the UI only when the image or the Crop region changes, and cache them in the app state.
