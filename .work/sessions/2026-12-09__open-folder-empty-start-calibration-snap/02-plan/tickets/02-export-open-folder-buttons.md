# Ticket 02: export-open-folder-buttons

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] Export panel shows **Open Figure folder**, enabled whenever the tab has a Project (like the rest of the Export group), that opens the current Figure's folder (`s.figure_folder()`) in the OS file manager.
- [ ] Export panel shows **Open export folder**, disabled until Export all… has written at least one file in this tab, then opening the folder Export all… wrote into (the tab's Export folder).
- [ ] The Export folder is a field on the tab in tabs.rs (e.g. `export_folder: Option<PathBuf>`), in memory for the current run only (not in Settings or the Project); a unit test shows two tabs keep separate Export folders and a new tab starts with none.
- [ ] A folder that cannot be opened (missing, opener failed) gives an error in the status line, never a panic.
- [ ] Folder opening is one small helper (Windows: `explorer <folder>`; else `xdg-open` / `open`) whose command construction is a pure function with a unit test.

**Files to Touch:**
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot
```

Expected:
fmt and clippy clean; all digiplot tests pass, including the new Export folder and opener-command tests.

**Notes:**

Export panel: app.slint "Export" GroupBox (side-panel 4, around line 2020). Export all… is `Ctx::export_all` (folder dialog) → `App::export_all(out)` in main.rs: record `out` as the tab's Export folder when `report.written` is not empty. Glossary: **Export folder**. Ticket 04 reuses the helper and the Export folder.
