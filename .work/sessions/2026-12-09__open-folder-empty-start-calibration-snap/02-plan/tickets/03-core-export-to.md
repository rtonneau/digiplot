# Ticket 03: core-export-to

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] digiplot-core has an Export-to API: given a Figure, a destination folder, a base name, the formats (JSON / CSV / Overlay) and the CSV layout, it returns the target paths `<base>.json`, `<base>.csv`, `<base>.overlay.png`, lists those that already exist (the clash list), and writes the checked formats.
- [ ] Base-name validation refuses an empty name, path separators, `..`, and characters invalid in Windows file names; no format checked and a missing destination folder are refused; refused input writes nothing.
- [ ] A temp-dir test shows the written JSON, CSV and Overlay bytes are identical to `save_export` / `export_csv` / `save_overlay` output for the same Figure.
- [ ] In-Project export names and content are unchanged (existing export tests still pass); no MCP changes.

**Files to Touch:**
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot-core/src/overlay.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core export
```

Expected:
fmt and clippy clean; existing and new export tests pass, including the content-identical test.

**Notes:**

Existing functions: `export_name`, `save_export(figure, folder)` and `export_csv(figure, layout)` in core export.rs; `save_overlay(figure, folder)` / `overlay_file_name` in overlay.rs. Refactor so a chosen base name can be used without changing in-Project names or content (ADR 0003, LiterArthur importer).
