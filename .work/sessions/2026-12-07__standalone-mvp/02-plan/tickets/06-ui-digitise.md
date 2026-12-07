# Ticket 06: ui-digitise

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Calibrate mode: four clicks X1, X2, Y1, Y2, each followed by value entry; a log10 toggle per axis; errors from core are shown, not swallowed
- [ ] Datasets panel: add, rename, delete, select the active Dataset; names validated by core
- [ ] Pick mode: click adds a Point to the active Dataset; drag moves one; Delete key or right-click removes one; a list shows each Point's calibrated (x, y)
- [ ] Ctrl+Z / Ctrl+Y undo and redo through core's History
- [ ] Metadata panel edits every metadata field (enum fields as combo boxes) and shows the `literarthur digitise …` command, copyable
- [ ] Export JSON and Export Overlay buttons write `<slug>.json` and `<slug>.overlay.png` into the Project folder and report the paths

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/view.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build -p digiplot
```

Expected:
clean checks; a manual run digitises a sample figure end to end, and the exported JSON imports with the `--ignored` test's procedure.

**Notes:**

All logic goes through `digiplot-core`; the UI holds only view state (zoom, pan, mode, selection). Sorting and calibrated values come from core.
