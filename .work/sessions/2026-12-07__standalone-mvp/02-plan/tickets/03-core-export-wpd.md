# Ticket 03: core-export-wpd

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `export_wpd(&Project)` returns WPD 4.x JSON: `version`, `axesColl` with one `XYAxes` entry (4 `calibrationPoints` with px/py/dx/dy, `isLogX`, `isLogY`), `datasetColl` entries with `name`, `axesName`, `data[{x, y, value:[x, y]}]`
- [ ] Values are rounded to 6 significant digits and always written as JSON floats (e.g. `10.0`, `1.5e-07`); exporting twice, and after save → reopen, gives byte-identical text
- [ ] Points are sorted by calibrated x, ties in pick order; empty Datasets are left out; export is refused without a complete Calibration
- [ ] `export_name` slugs the figure name (`Fig. 35` → `fig-35`), else the Project name
- [ ] `digitise_command(&Project, export_path)` builds the `literarthur digitise …` line from the metadata that is set
- [ ] A committed fixture `crates/digiplot-core/tests/fixtures/fig-1.json` is produced by the exporter (a test checks it is still identical) and an `#[ignore]` integration test imports it with `literarthur --root <tmp> digitise …` into a scratch base, checks the reported record count and that `literarthur --root <tmp> check` passes on the records kind (or the whole base, whichever is minimal)

**Files to Touch:**
- `crates/digiplot-core/Cargo.toml`
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot-core/tests/fixtures/fig-1.json`
- `crates/digiplot-core/tests/literarthur_import.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test -p digiplot-core --test literarthur_import -- --ignored
```

Expected:
all tests pass; the ignored test reports the records added by the real `literarthur digitise`.

**Notes:**

Read the LiterArthur importer (`crates/core/src/digitise.rs`) and command (`crates/cli/src/digitise.rs`) in `${DEV_DIR}/AICODE/LiterArthur`, read-only, to build the minimal scratch base (`papers/<folder>/`, `tags.toml`, whatever card or `records.yaml` the command needs). Never run it with a root inside the LiterArthur repository. ADR 0003 for the number format: write floats with a custom formatter, not serde_json's default.
