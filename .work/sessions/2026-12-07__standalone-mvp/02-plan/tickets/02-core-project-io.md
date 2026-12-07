# Ticket 02: core-project-io

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `Project::create(image_path, folder)` makes `<name>.digiplot/`, copies the image into it (original extension kept), reads its pixel size, and writes `project.json`
- [ ] `save` and `open` round-trip the whole Project (image reference, size, Crop region, Calibration, Datasets, metadata) with equality
- [ ] `project.json` carries a format version; opening an unknown version or a folder whose image is missing fails with a clear error
- [ ] Only PNG and JPEG are accepted; tests use temp directories

**Files to Touch:**
- `crates/digiplot-core/Cargo.toml`
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core
```

Expected:
all tests pass, including create → save → open equality and a missing-image error.

**Notes:**

ADR 0002. The image file name inside the folder is fixed (`image.png` / `image.jpg`) so the folder can be renamed freely. Saving writes atomically (temp file + rename).
