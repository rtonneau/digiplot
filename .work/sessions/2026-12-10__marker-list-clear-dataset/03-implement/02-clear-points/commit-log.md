# Ticket 02: clear-points

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step pieces (clippy run before, fmt/wasm/vitest/playwright after):
`cargo test` (all suites ok: digiplot-core 565, digiplot-mcp 28 + stdio 6, others ok, 0 failed),
`cargo clippy --all-targets -- -D warnings` (clean), `cargo fmt --check` (exit 0),
`bash scripts/build-wasm.sh` (exit 0), `cd web && npm test` (20 passed),
`npx playwright test e2e/clear-points.spec.ts` (3 passed: chromium, firefox, webkit).
Output kept in `.scratch/tests/2026-12-10__marker-list-clear-dataset/evidence/t02-*.txt`.

## Review Notes

Parent: base fb5a85e3aa1a67efed50f24fdcad5fea1301d885; working tree clean before the ticket; recovery passes used: 0.

Checked each criterion: core op `ClearPoints` (one undo step, `OpError::NothingToClear` "Dataset X has no Points", tested in ops.rs); editor `clear_points` and `clear_points_prompt` (unit-tested); MCP `clear_points` tool (listed in both name assertions, stdio test covers clear, refusal, undo; docs/mcp.md updated; live path uses the same Operation apply); desktop "Clear points" button with a confirmation popup (new `clear-points-dialog`, no existing confirm popup fit), disabled when empty (built, not run interactively); web button using window.confirm, disabled state, wasm `clearPoints`/`clearPointsMessage`, Playwright spec covers cancel, confirm, Undo. No headless.rs or datasets.ts change was needed. Single-point text uses "1 Point".

Parent: after the implementer stopped, changed the single-Point prompt to "Delete the 1 Point of MC?" (test updated). Independent review (ticket changes a public API: new Operation and MCP tool), base fb5a85e: no findings. Gaps it noted: evidence predated the parent edit, so the parent re-ran full `cargo test` (all suites ok), clippy -D warnings and fmt --check on the final tree: clean. The desktop dialog has no automated check (accepted; the core prompt and Operation are tested and the web flow is covered by Playwright). Accepted.

## Blockers / Challenges

None. (A tool description with a stray double space failed the mcp_stdio single-space assertion; fixed.) The desktop dialog was compiled but not exercised by a UI test.

## Commits

- 21f91fa feat: clear all Points of a Dataset, with confirmation (ticket 02)

## Time Spent

15m (ticket-start.js to ticket-complete.js)
