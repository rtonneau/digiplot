# Ticket 01: marker-box-needs-colour

**Status:** ✅ Done

## Local Test Result

Ran each part of the Verification Step: `cargo test -p digiplot-core add_marker` (5 passed), `cargo test -p digiplot-mcp` (28 + 7 passed), `cargo test -p digiplot` (123 passed), `cargo clippy --all-targets -- -D warnings` (clean), `cargo fmt --check` (clean), `bash scripts/build-wasm.sh` (ok), `cd web && npx playwright test markers` (9 passed on chromium, firefox, webkit, including the new case). Full `cargo test -p digiplot-core` also passed (607).

## Review Notes
Parent: base d3fcc662cd95b8d08109f505fa3300f5fe50f9bd; pre-existing changes: only gps session state (.session-config.json, 03-implement/), owned by the scripts. Mode: delegate.


Core: new `OpError::NoColourInBox` replaces the centre fallback; the check runs before anything is pushed, so list and history are unchanged (new core test asserts equality of History). Listed-marker selection is unchanged. Wasm and desktop already show OpError as "Refused: {e}" on the error status, so no change was needed in their code; desktop test extended with a white box. MCP description, AddMarker doc and docs/mcp.md updated; the MCP stdio test now checks the error text. Existing core tests that relied on the fallback now box real symbols (boxed centroids shifted by a half pixel to 100.5/96.0 and 26.0). Playwright case added to web/e2e/markers.spec.ts.


Parent review (independent reviewer, sonnet, base d3fcc66): no defects; two P3 nits (AddMarker doc comment wrap, one-branch success message clause) accepted as cosmetic, not fixed. Acceptance: all criteria met, implementer's verification (core 607, mcp, desktop 123, clippy, fmt, Playwright markers 9 on 3 browsers) credible; wasm lib.rs needed no change (marker_op already reports OpError as 'Refused: …').

## Blockers / Challenges

None

## Commits

- f2af969 fix: a Marker box with no Dataset-colour pixel adds nothing (ticket 01)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
