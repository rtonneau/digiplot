# Ticket 07: project-panel-tree

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.56)
**Effort:** high

**Acceptance Criteria:**
- [ ] The Project panel shows a tree: the Project name → its Figures (display names) → their Datasets with point counts.
- [ ] Selecting a Figure shows it on the canvas with its own view (zoom/pan kept per Figure). Selecting a Dataset also selects that Dataset.
- [ ] The tab holds the active Figure index, and every panel and canvas action works on that Figure.
- [ ] The tab title shows the Project name. When there are several Figures, the status line names the active one.
- [ ] A pure function builds the tree rows (kind, depth, label, count) and is unit-tested.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot
```

Expected:
fmt and clippy are silent. `test result: ok`, including:
- the `tree_rows_*` tests: one Figure, two Figures with Datasets;
- a tabs test showing that switching Figure keeps each Figure's view.

**Notes:**

Slint has no tree widget: an indented ListView of rows built on the Rust side is enough. Use a Project with two Figures created through ticket 3's core operation in the tests; the GUI's add buttons come in ticket 8.
