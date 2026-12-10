# Ticket 02: clear-points

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] Core: `Operation::ClearPoints { dataset }` (`{"op": "clear_points", "dataset": "MC"}`) removes every Point of the Dataset as one undo step, and undo restores them. On a Dataset with no Points it is refused with an `OpError` (e.g. "Dataset MC has no Points") and adds no undo step.
- [ ] Core editor: a `clear_points` helper in `editor/mod.rs`, wired like `clear_zone_stamps`, plus a pure function giving the confirmation text ("Delete all N Points of <Dataset>?") and whether the button is enabled. Both are unit-tested.
- [ ] MCP: a `clear_points` tool, headless and live, with no confirmation. It returns the refusal message for an empty Dataset. It is in the tool-name list, the `mcp_stdio.rs` exact-names assertion is updated, and the tool is documented in `docs/mcp.md`.
- [ ] Desktop: a "Clear points" button under the Points table shows the confirmation. Confirming clears the active Dataset and cancelling changes nothing. The button is disabled when the Dataset has no Points.
- [ ] Web: the same button, confirmation and disabled state. The Playwright spec `web/e2e/clear-points.spec.ts` covers cancel (Points kept), confirm (Points gone), and Undo (Points back).

**Files to Touch:**
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot-wasm/src/lib.rs`
- `web/src/points-table.ts`
- `web/src/datasets.ts`
- `web/e2e/clear-points.spec.ts` (new)
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && bash scripts/build-wasm.sh && cd web && npm test && npx playwright test e2e/clear-points.spec.ts
```

Expected:
All Rust, Vitest and Playwright tests pass, including the new clear_points tests. Clippy and fmt report nothing.

**Notes:**

Follow how `RemovePoint` and `ClearZones` are wired through ops.rs, the editor helpers, the MCP tools, the Control port (live) and the wasm binding. The desktop app may already have a confirmation popup (look for one in app.slint); reuse it if so.
