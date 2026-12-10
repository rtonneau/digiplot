# Ticket 02: web-side-bar

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] The web right side shows a vertical side bar with five items (glyph over name, with a tooltip): Project ▣, Calibration ✛, Datasets ◉, Metadata ⓘ, Export ⇩. Glyphs and tooltips are the desktop's.
- [ ] One panel group shows at a time:
  - clicking an item shows its group,
  - clicking the active item closes the panel, which widens the canvas,
  - entering Calibrate mode opens Calibration.
- [ ] The first item shown when a tab opens follows the desktop's `SidePanel::STARTUP`.
- [ ] Project holds Figures and Shared metadata. `MetadataPanel` is split so Shared metadata lives here.
- [ ] Calibration holds the Calibration panel. It is no longer hidden outside Calibrate mode.
- [ ] Datasets holds, in this order:
  1. the Datasets list and colour,
  2. the Markers and Lines Snap boxes (moved off the toolbar; same settings, testids and tooltips),
  3. Auto-trace,
  4. Trace zone,
  5. the Points table.
- [ ] Metadata holds the Figure's own metadata. Export holds the Export panel.
- [ ] The toolbar keeps Snap, Grid, Loupe, Help, Settings, About and the readout. When Snap is off, the moved Markers and Lines boxes are greyed out as before.
- [ ] Vitest covers the side-bar logic (show, toggle closed, Calibrate opens Calibration). The Playwright e2e open the right item before using a panel, and pass.

**Files to Touch:**
- `web/src/side-bar.ts` (new)
- `web/src/side-bar.test.ts` (new)
- `web/src/main.ts`
- `web/src/metadata.ts`
- `web/src/datasets.ts`
- `web/src/style.css`
- `web/e2e/*.spec.ts`

**Verification Step:**

Run:
```bash
cd web && npm run build && npm test && npx playwright test
```

Expected:
The build succeeds, every Vitest test passes (including the new side-bar tests), and every Playwright spec passes on Chromium, Firefox and WebKit.

**Notes:**

- Mirror the desktop's rules in `crates/digiplot/src/state.rs`: `side_panel_after_click`, the `SidePanel` order, `STARTUP`, and the Calibrate-mode switch in `main.rs` around line 1118. Do not change the desktop.
- Keep each panel class as is. Only regroup the elements in containers that the side bar shows and hides.
- The Snap option boxes' state lives in `main.ts` (`snapOptionBoxes`, `syncSnapBoxes`). Hand the Markers and Lines label nodes to the Datasets group rather than duplicating the settings logic.
