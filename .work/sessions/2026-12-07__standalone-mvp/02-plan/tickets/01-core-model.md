# Ticket 01: core-model

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `Calibration` maps pixel → value and value → pixel for linear and log10 axes, with no rotation or skew (x from X1/X2 pixel x, y from Y1/Y2 pixel y); round trips agree within 1e-9 relative
- [ ] A log axis refuses Calibration values ≤ 0, and identical X1/X2 (or Y1/Y2) pixel positions or values are refused with a clear error
- [ ] `Dataset` names must be unique and non-blank; Points are stored as pixels, and their values are computed only when a Calibration is complete
- [ ] Metadata struct: all fields optional; `source`, `record type` and `x condition` are enums restricted to LiterArthur's values (main|si; amount|beam|gvalue|rate; the 9 conditions)
- [ ] Crop region stored as a rectangle in full-image pixels
- [ ] `History` gives undo/redo over Project snapshots; a new edit clears the redo stack
- [ ] Everything derives serde Serialize/Deserialize; unit tests cover all of the above

**Files to Touch:**
- `crates/digiplot-core/Cargo.toml`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot-core/src/calibration.rs`
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/metadata.rs`
- `crates/digiplot-core/src/history.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core
```

Expected:
fmt and clippy clean; all digiplot-core tests pass, including calibration round trips for lin/lin, log/lin, lin/log, log/log.

**Notes:**

The vocabulary is in `.work/GLOSSARY.md`. Pixel coordinates are f64, with y pointing down (image convention). No I/O in this ticket.
