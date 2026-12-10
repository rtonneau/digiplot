# Ticket 01: marker-box-needs-colour

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `Operation::AddMarker` returns a new `OpError` (for example `NoColourInBox`) when no pixel in the box passes the Dataset colour test; nothing is added and the undo history does not change.
- [ ] A box around a listed marker still selects it, and a box with Dataset-colour pixels still adds a marker as before.
- [ ] In Marker mode on web and desktop, a box over white background adds no marker, and the status line says that no pixel of the Dataset colour is in the box.
- [ ] The MCP `add_marker` tool returns the error text for such a box.
- [ ] The `AddMarker` doc comment, the MCP `add_marker` tool description (`tools.rs`) and `docs/mcp.md` no longer mention the box-centre fallback.
- [ ] A Playwright case in `web/e2e/markers.spec.ts` draws a box over white in Marker mode and asserts the status text and an unchanged Marker list.

**Files to Touch:**
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `docs/mcp.md`
- `web/e2e/markers.spec.ts`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core add_marker && cargo test -p digiplot-mcp && cargo test -p digiplot && cargo clippy --all-targets -- -D warnings && bash scripts/build-wasm.sh && cd web && npx playwright test markers
```

Expected:
All tests pass, including a new core test where a box over a white region gives the new error and leaves the Marker list unchanged, and the new Playwright case; clippy prints no warnings.

**Notes:**

The fallback is at `ops.rs` `add_marker`: `found.map_or(centre, …)`. Replace it with an early error. Check how the wasm `pointer_up` path (lib.rs around the `Action::AddMarker` arm) and the desktop `Action::AddMarker` arm report an `OpError`: they should show it as a status error, not panic. Update existing tests that relied on the centre fallback.
