# Ticket 03: web-snap-options

**Status:** ✅ Done

## Local Test Result

`cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test && bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/ && cd web && npm test`: all passed (cargo tests ok, node 23/23 incl. new setSnapOptions test, Vitest 20/20). Also `npx playwright test calibrate-and-pick --project=chromium`: 6/6 passed (new test of toolbar/Settings sync). First node run of the Grid case failed (hover 2 px from the line, outside the snap radius); fixed by hovering at 40.4.

## Review Notes

Settings fields snapGrid/snapLines/snapMarkers with defaults and old-settings test; binding `setSnapOptions` stored in Editor and used by all snap calls; toolbar Grid/Lines/Markers checkboxes (disabled while Snap is off) and three Settings rows kept in sync via syncSnapBoxes; canvas draws vertical/horizontal as own line, crossing as cross with ring (this also applies to Calibration previews, which previously drew a circle); Snap tooltip updated (help texts already come from core). No existing e2e relied on curve snap (all uncheck Snap or passed with Lines off), so none needed Lines turned on. Only chromium run for e2e.

**Parent (acceptance):**
- Base: 96c95316247a18b029af09fc248ac785be688a84. Pre-existing changes: only session state.
- Mode: delegated (gps-implementer, sonnet, medium). Review: the parent inspected the diff directly. The `risk` policy needs no independent reviewer: there is no security, migration or public API change, and the automated verification passed.
- Checked: the toolbar and Settings dialog stay in sync (the dialog's change runs `syncSnapBoxes`, and the dialog reads the current settings when it opens); `setSnapOptions` is applied with the settings and on every option change.
- Accepted side effect: the Calibration Snap preview on the web canvas now draws a line or a ring-cross instead of a generic circle, the same look as the desktop app.
- Parent verification: fmt, clippy `-D warnings`, `cargo test`, `scripts/build-wasm.sh`, the node binding tests and Vitest (20/20) exit 0; output in `.scratch/tests/2026-12-10__opt-in-snap-lines-markers/03-parent-verify.txt`.
- Gaps: Playwright ran on Chromium only (implementer, 6/6); CI runs Firefox and WebKit.
- Accepted: all Acceptance Criteria met, verification passes, no open findings.

## Blockers / Challenges

None

## Commits

- 76e0b18 feat(web): Grid, Lines, Markers Snap options in the web app and binding (ticket 03)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
