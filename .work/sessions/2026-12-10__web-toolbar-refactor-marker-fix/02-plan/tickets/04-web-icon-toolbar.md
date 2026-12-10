# Ticket 04: web-icon-toolbar

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `assets/icons/` holds our own SVGs: undo, redo, calibrate, navigate, pick, marker, zone, magnet (U shape), save, chevron-down. They are simple strokes, suited to both Vite inlining and Slint `@image-url`.
- [ ] The web Toolbar is, in order: Undo and Redo (icons only), Calibrate, Navigate, Pick, Marker and Zone (icon + label), the Snap split button, and Save (icon only). Each has a tooltip with its name and shortcut. The testids `mode-*`, `save` and `snap` are kept.
- [ ] Snap split button: the magnet toggles Snap (pressed look when on, testid `snap`, `aria-pressed`). The ▾ (testid `snap-menu`) opens a popover with the Grid / Lines / Markers checkboxes (testids `snap-grid`, `snap-lines`, `snap-markers`), greyed out while Snap is off, closed by Escape or an outside click.
- [ ] The Datasets panel keeps its Lines/Markers boxes, in sync both ways with the popover and the Settings dialog.
- [ ] The options row keeps Loupe, Help, Settings…, About and the readout. The Snap checkbox and Grid leave it.
- [ ] The icons follow the light and dark themes: each SVG strokes with `currentColor`, and a toolbar test asserts it.
- [ ] `web/src/toolbar.test.ts` asserts the button order, each tooltip (name and shortcut), the active mode and the Snap popover's enable/sync behaviour.

**Files to Touch:**
- `assets/icons/*.svg`
- `web/src/main.ts`
- `web/src/toolbar.ts`
- `web/src/toolbar.test.ts`
- `web/src/style.css`
- `web/vite.config.ts`
- `web/e2e/*.spec.ts`

**Verification Step:**

Run:
```bash
cd web && npm run build && npm test && npx playwright test
```

Expected:
The build succeeds, Vitest passes (including new toolbar tests for order, active mode, the Snap popover and sync), and Playwright passes on all three browsers.

**Notes:**

Vite needs `server.fs.allow` (or an alias) to import `../assets/icons/*.svg?raw` from outside `web/`. Inline the SVG markup so CSS `currentColor` themes it. Consider moving the toolbar build out of `main.ts` into `web/src/toolbar.ts` so it can be unit-tested. A snap-option sync helper exists already (`syncSnapBoxes` in `main.ts`): extend it to the popover boxes, without a second source of truth.
