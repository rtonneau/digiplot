# Ticket 04: trace-zones-core

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `Dataset` gains an ordered list of zone stamps (brush stroke: points + radius; rectangle; circle; each include/exclude/erase), `#[serde(default)]`.
- [ ] A core function rasterises stamps in order over the Crop region; later stamps replace earlier ones; erase clears.
- [ ] Auto-trace rule: no include → whole Crop region; any include → only include; exclude always removed; tested headless.
- [ ] Operations add a zone stamp (rect, circle or stroke) and clear a Dataset's zones, each one undoable step; MCP tools expose them; `docs/mcp.md` documents them.
- [ ] Projects saved without zones load; the Export is unchanged.
- [ ] The Agent view draws the target Dataset's zones (translucent green/red) so an agent can see them.

**Files to Touch:**
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/trace.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/agent_view.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass, including tests for each branch of the include/exclude rule, stamp order, and loading an old project.json.

**Notes:**

ADR 0006. Coordinates are full-image pixels like everything else. Drawing zones in the Agent view is a small addition that keeps agents able to verify zones; if it bloats the ticket, keep it minimal.
