# Ticket 01: figure-project-split

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.74)
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] `digiplot-core` has a `Figure` (slug, image file and size, crop, Calibration, Datasets, Metadata) and a `Project` (name, Shared metadata, ordered Figures, at least one). Today's per-image methods live on `Figure`.
- [ ] Ops, export, overlay and agent-view functions take a `&Figure` (or a Project and a Figure index); a one-Figure Project behaves exactly as before.
- [ ] Figure export name: the slug of metadata `figure`, else the Figure slug, else `export`. A Figure built from a format-1 file gets the slug of the old Project name (else of the image stem), so its Export and Overlay file names are unchanged.
- [ ] Format 1 is still read and written; there is no on-disk change in this ticket.
- [ ] The GUI, MCP (headless and live) and all tests run on Figure 0, or on the tab's active Figure index (always 0 for now).
- [ ] `crates/digiplot-core/tests/literarthur_import.rs` passes unchanged.

**Files to Touch:**
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot-core/src/history.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/control.rs`
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot-core/src/overlay.rs`
- `crates/digiplot-core/src/agent_view.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy are silent. Every `test result:` line reads `ok`, including:
- the unchanged `literarthur_import` tests;
- new `export` tests for the Figure export-name rule: metadata figure, slug fallback, and a format-1 Project keeping its old file name.

**Notes:**

The cheapest split is probably to rename today's `Project` to `Figure` and add a new `Project` wrapper, so ops, export and overlay keep their logic. Keep all LiterArthur-facing logic in core. Do not change `project.json` here: serialise the one Figure in today's format-1 shape.
