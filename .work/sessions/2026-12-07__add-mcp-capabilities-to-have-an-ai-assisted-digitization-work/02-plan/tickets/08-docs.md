# Ticket 08: docs

**Model:** fast
**Model (Jev):** haiku-5.5 (confidence 0.98)
**Effort:** low

**Acceptance Criteria:**
- [ ] `docs/mcp.md` describes both modes, launch commands, the tools and the agent workflow (including that a human compares the Overlay with the PDF page and the agent runs `literarthur digitise` itself).
- [ ] AGENTS.md Layout lists `crates/digiplot-mcp` and `docs/mcp.md`.

**Files to Touch:**
- `docs/mcp.md`
- `AGENTS.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All three pass.

**Notes:**

Keep the tool list in sync with `crates/digiplot-mcp/src/tools.rs`.
