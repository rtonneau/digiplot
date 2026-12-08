# Ticket 03: line-sampling-ui-and-mcp

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] The GUI trace row has a Line sampling dropdown beside N ("Along curve" / "Even in x"), also in Settings as the default. It is stored in settings.json as `trace_sampling`, default along the curve, and a settings.json without the field still loads.
- [ ] A GUI trace sends the chosen sampling. The control/Live path carries it.
- [ ] The MCP `auto_trace` tool takes an optional `sampling` argument (`along_curve` | `even_x`, default `along_curve`), described in its schema and tool description.
- [ ] docs/mcp.md and CHANGELOG describe Line sampling and the new default.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `docs/mcp.md`
- `CHANGELOG.md`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass (including settings load without `trace_sampling` and the MCP `sampling` argument); clippy and fmt report nothing.

**Notes:**

Follow how `trace_kind` and `trace_n` flow today (settings.rs, `set_default_trace_n`, the trace row and the Settings panel in app.slint). Use the glossary term "Line sampling" in user-facing text.
