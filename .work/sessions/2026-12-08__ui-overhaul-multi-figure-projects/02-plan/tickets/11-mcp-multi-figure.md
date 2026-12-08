# Ticket 11: mcp-multi-figure

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.64)
**Effort:** high

**Acceptance Criteria:**
- [ ] Every Operation, view, export and state request accepts an optional `figure` (slug or index). The live default is the window's active Figure. The headless default is the only Figure, and with several Figures the call fails with an error listing them.
- [ ] A `figure` argument never changes the window's active Figure.
- [ ] New tools: `list_figures`, `add_figure` (image path, Shared metadata prefill), `export_csv` (layout), `export_all` (folder, layout), and `set_shared_origin`.
- [ ] Live mode applies each call as one undoable step in the window.
- [ ] Control protocol messages gain an optional `figure` field (serde default), so an older client still works.
- [ ] docs/mcp.md documents `figure`, the new tools and the headless default rule.

**Files to Touch:**
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/control.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/src/remote.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy are silent. Every `test result:` line reads `ok`, including:
- a new two-Figure test in `mcp_stdio.rs` (headless): list_figures, add_figure, an operation on the second Figure by `figure`, export_all, and the ambiguity error without `figure`;
- a live test in `crates/digiplot/src/control.rs` (the real `Remote` client against the real dispatcher): an Operation with `figure` changes that Figure, leaves the active Figure, and is one undo step;
- a control-protocol test that a request without `figure` still parses.

**Notes:**

ADR 0005: the Operation vocabulary lives in core, so both executors share it. Keep the existing tool names and arguments; `figure` is additive.
