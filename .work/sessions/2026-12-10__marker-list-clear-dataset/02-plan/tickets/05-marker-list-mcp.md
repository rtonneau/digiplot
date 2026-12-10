# Ticket 05: marker-list-mcp

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] MCP tools `detect_markers`, `list_markers`, `add_marker`, `remove_marker` and `markers_to_points` call the ticket 3 Operations (or ProjectState for `list_markers`), headless and live (Control port). They are in the tool-name list, and the `mcp_stdio.rs` exact-names assertion is updated.
- [ ] `list_markers` returns each marker's index, pixel position, data value (when calibrated) and whether it was detected or boxed.
- [ ] `docs/mcp.md` documents the tools and where they fit in the workflow.
- [ ] MCP stdio tests cover detect, add by box, remove and markers_to_points headless.
- [ ] A live test in `crates/digiplot/src/control.rs` (next to the existing `apply_op` tests) covers `detect_markers`, the one image-needing call, through the Control port path.

**Files to Touch:**
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/src/remote.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-mcp && cargo test -p digiplot && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass, including the new headless and live Marker list tests. Clippy and fmt report nothing.

**Notes:**

Mirror how `auto_trace` (which needs the image) is wired for headless and live.
