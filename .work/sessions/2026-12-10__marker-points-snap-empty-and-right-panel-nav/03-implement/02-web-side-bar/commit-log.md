# Ticket 02: web-side-bar

**Status:** ✅ Done

## Local Test Result

`cd web && npm run build && npm test && npx playwright test`, run as three steps.
- `npm run build`: tsc and vite build succeeded.
- `npx vitest run`: 4 files, 25 tests passed (includes the new `side-bar.test.ts`: rules, show / toggle closed, Calibrate opens Calibration).
- `npx playwright test`: 65 passed, 2 skipped (the clipboard paste test on Firefox and WebKit, skipped before this ticket), on Chromium, Firefox, WebKit and the perf project. The first full run had one WebKit failure in the zones spec (autotrace.spec.ts:111) which passed on the rerun with no change to that spec's logic, so it looks flaky.

## Review Notes

Checked each criterion against `web/src/side-bar.ts` and `main.ts`:
- Bar with five items (glyph over name, desktop tooltips); `SIDE_ITEMS`, `STARTUP` (calibration), `afterClick` and `afterMode` mirror `SidePanel`, `side_panel_after_click` and the Calibrate switch.
- Project: Figures and Shared metadata (`MetadataPanel.sharedElement`, split from `element`). Calibration: always in its group, no longer hidden outside Calibrate mode. Datasets: list and colour, Markers and Lines boxes (same label nodes, testids, tooltips), Auto-trace, Trace zone, Points table. Metadata: the Figure's own metadata. Export: Export panel.
- Toolbar keeps Snap, Grid, Loupe, Help, Settings, About and the readout; `syncSnapBoxes` still greys out the moved boxes.
- Calibrate mode opens Calibration only on entering the mode, so a user who closes it stays closed.
- e2e: new `e2e/side.ts` helper `openPanel`; specs open the right item first; `SIDE_WIDTH` is now 364 (panel 300 + bar 64).
- No review rounds yet.

## Blockers / Challenges

None

## Commits

- 144b3dc feat(web): desktop-style side bar; Markers and Lines snap boxes in Datasets (ticket 02)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
