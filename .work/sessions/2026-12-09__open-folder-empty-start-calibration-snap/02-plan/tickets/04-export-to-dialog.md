# Ticket 04: export-to-dialog

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] Export panel has **Export to…**, opening an in-window dialog for the current Figure with: JSON / CSV / Overlay checkboxes (all on by default), the CSV layout (Long / WPD, the saved setting), a destination folder field with Browse… (default: the tab's Export folder, else the Figure's folder), and an editable base name (default: the Figure's export name).
- [ ] Export calls ticket 03's API; if the clash list is not empty the dialog lists those files and asks Overwrite / Cancel before writing; Cancel writes nothing.
- [ ] Refused input (ticket 03's validation) shows its message in the dialog and writes nothing.
- [ ] After a successful write the destination becomes the tab's Export folder (Open export folder opens it) and the status line names the written files.
- [ ] The dialog's pure decisions (default folder from the tab's Export folder else Figure folder; default base name) are unit-tested in state.rs.

**Files to Touch:**
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy clean; all workspace tests pass, including the new dialog-default tests.

**Notes:**

Dialog style: follow the existing in-window dialogs in app.slint (Settings, draft question). Browse… uses rfd `pick_folder` like Export all… (`Ctx::export_all`). Reuse the folder opener and the tab Export folder from ticket 02.
