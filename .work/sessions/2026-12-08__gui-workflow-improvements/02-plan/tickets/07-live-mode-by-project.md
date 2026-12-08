# Ticket 07: live-mode-by-project

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] The Control protocol has a list-tabs request (folder, name, active, dirty) and an optional Project folder on each Operation; none → the active tab.
- [ ] Operations on a background tab apply to that tab's History without switching tabs.
- [ ] An unknown Project returns an error listing the open tabs.
- [ ] `digiplot-mcp` gains a list-tabs tool and a `project` parameter in live mode; `docs/mcp.md` and `mcp_stdio.rs` updated.

**Files to Touch:**
- `crates/digiplot-core/src/control.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot-mcp/src/remote.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass, including GUI-side dispatcher tests targeting a background tab and the no-Project fallback.

**Notes:**

Old clients that send no Project must keep working (ADR 0005 protocol, hello handshake unchanged).
