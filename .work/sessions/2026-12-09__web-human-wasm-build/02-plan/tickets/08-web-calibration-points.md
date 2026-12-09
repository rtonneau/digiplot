# Ticket 08: web-calibration-points

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Calibration: run of X1, X2, Y1, Y2 (three clicks with Shared origin), typed values, Apply, Recalibrate, Esc steps back, cross drags, Snap toggle with Alt to place freely, Rotation correction, log10 axes, and the hint texts from core
- [ ] Datasets: add, rename, colour (presets or hex), delete, active Dataset. Points: click to add, drag to move, select, delete, nudge with the arrow keys. The points table shows computed values. The cursor readout shows calibrated values
- [ ] Undo and redo through core's History. Loupe at 2×, 4× and 8×. Shortcuts match `SHORTCUT_HELP`, with a help panel
- [ ] Playwright e2e in all three engines: open the image of a golden fixture, calibrate with its Calibration pixels and values, click its Points, download the WPD JSON, and compare it with the golden export byte for byte. Undo and redo of one Point round-trip the scene

**Files to Touch:**
- `web/src/calibration.ts`
- `web/src/datasets.ts`
- `web/src/points-table.ts`
- `web/src/loupe.ts`
- `web/src/shortcuts.ts`
- `web/src/shortcuts.test.ts`
- `web/src/canvas.ts`
- `web/src/main.ts`
- `web/e2e/calibrate-and-pick.spec.ts`

**Verification Step:**

Run:
```bash
wasm-pack build crates/digiplot-wasm --target web --release --out-dir ../../web/pkg && cd web && npm run build && npm test && npx playwright test
```

Expected:
build succeeds; Vitest passes; Playwright passes in all three engines, including the byte-identical export check

**Notes:**

The canvas forwards pointer events in screen pixels and draws what the scene says. Hit-testing, snapping and click-versus-drag stay in core. For the e2e, convert fixture image pixels to screen pixels through the scene's View.
