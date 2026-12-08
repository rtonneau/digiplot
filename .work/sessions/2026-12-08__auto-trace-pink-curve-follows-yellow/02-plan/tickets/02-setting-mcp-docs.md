# Ticket 02: setting-mcp-docs

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] settings.json has `trace_follow_hidden` (default true; older files without it load as true). It has a settings test like the existing `trace_sampling` ones.
- [ ] A checkbox "Follow other curves where hidden" in the Datasets trace row (next to Line sampling) and in Settings sets the default and is passed into `Operation::AutoTrace`.
- [ ] The MCP `auto_trace` tool takes an optional `follow_hidden` boolean (default true), described in its tool description and in docs/mcp.md.
- [ ] fmt, clippy (all targets, -D warnings) and the full `cargo test` pass.

**Files to Touch:**
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/ui/*.slint`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
No fmt diff, no clippy warnings, all workspace tests pass.

**Notes:**

Follow how `trace_sampling` is plumbed end to end (settings.rs, main.rs `set_default_trace_sampling`, `ui.set_trace_sampling`, `settings_set_trace_sampling`, MCP `sampling` argument) and mirror it for the boolean.
