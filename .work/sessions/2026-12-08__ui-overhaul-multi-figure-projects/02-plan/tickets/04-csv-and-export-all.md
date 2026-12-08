# Ticket 04: csv-and-export-all

**Model:** medium
**Model (Jev):** sonnet-5.5 (confidence 0.44)
**Effort:** medium

**Acceptance Criteria:**
- [ ] `export_csv(figure, layout)` in core:
  - Long layout: a `dataset,x,y` header, then one row per Point.
  - WPD layout: a names row, an `X,Y` row, then the points side by side.
  - Values follow the WPD JSON's export order and 6-significant-digit formatting, and names are RFC 4180 quoted.
- [ ] `export_csv` refuses an uncalibrated Figure with the same error as the JSON export.
- [ ] `export_all(project, project_folder, out_folder, layout)` loads each Figure's image from its Figure folder. It writes `<export-name>.json`, `<export-name>.csv` and the Overlay PNG for each calibrated Figure with Points, suffixing clashes `-2`, `-3`... It returns the written files and the skipped Figures with reasons (uncalibrated, no Points, image missing).

**Files to Touch:**
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot-core/src/overlay.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core csv && cargo test -p digiplot-core export_all && cargo clippy --all-targets -- -D warnings
```

Expected:
Both test runs print `test result: ok` with at least one test each:
- the `csv_*` tests: long layout, WPD layout, a quoted name, an empty Dataset;
- the `export_all_*` tests: two Figures with real image files, a clash suffix, skipped Figures.

clippy is silent.

**Notes:**

Reuse `export_order`, `format_value`, `export_name` (ticket 1's Figure rule) and the Overlay function the Export Overlay button already calls. The CSV layout setting itself (GUI) is ticket 6.
