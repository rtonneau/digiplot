# Ticket 04: web-icon-toolbar

**Status:** ✅ Done

## Local Test Result

Ran `cd web && npm run build && npm test && npx playwright test` (output kept in `.scratch/tests/2026-12-10__web-toolbar-refactor-marker-fix/evidence/04-verify.txt`), exit 0:
- `npm run build` (check-licences, tsc --noEmit, vite build): built in 415 ms.
- `npm test`: 6 test files, 43 tests passed (new `toolbar.test.ts`: 9 tests).
- `npx playwright test`: 83 passed, 2 skipped (the existing "pastes a clipboard image" on Firefox and WebKit), on chromium, firefox, webkit and the perf project (Auto-trace 1.86x native).

## Review Notes
Parent: base 69c376b45ce73208cb6c5f7487e0f3080d8eaadc; pre-existing changes: only gps session state, owned by the scripts. Mode: delegate.

- Icons: ten stroke-only SVGs in `assets/icons/` (24x24, `stroke="currentColor"`, `fill="none"`). `toolbar.test.ts` asserts each has `currentColor` and no colour of its own.
- Toolbar: new `web/src/toolbar.ts` (class `Toolbar`, built once, `update` and `syncSnap`), order Undo, Redo, Calibrate, Navigate, Pick, Marker, Zone, Snap split, Save; testids `mode-*`, `save`, `snap` kept (`snap` is now a button with `aria-pressed`; `snap-menu` is the chevron). Icons are inlined via `?raw` imports; `vite.config.ts` gets `server.fs.allow: [".."]`.
- Tooltips: Undo (Ctrl+Z), Redo (Ctrl+Y), Save (Ctrl+S). The three mode-less shortcuts do not exist (the grill said shortcuts do not change), so the five mode buttons' tooltip is their name only; Snap's tooltip is the old long text, which ends with the Alt hint. Parent may want to rule on this reading of "name and shortcut".
- Snap popover: opens with the chevron, closes on Escape (which also stops the page's own Escape from running while it is open) or a pointerdown outside; document listeners exist only while open. Boxes greyed out while Snap is off (disabled plus `.snap-off`). With no Project shown every Toolbar button is disabled, the popover included.
- Sync: one `changeSnap` in `main.ts` stores the settings and calls `syncSnapBoxes`, which updates the magnet, the popover boxes and the Datasets boxes from `settings`. The Settings dialog already went through `syncSnapBoxes`. The Datasets boxes (Lines, Markers) are now separate nodes with testids `datasets-snap-lines` and `datasets-snap-markers` (the popover owns `snap-lines`/`snap-markers`/`snap-grid`); they now appear in Lines, Markers order (was Markers, Lines).
- Options row keeps Loupe, Help, Settings…, About and the readout; the Snap checkbox and Grid left it.
- e2e: `side.ts` gets `setSnap` and `openSnapMenu`; the `snap.check()/uncheck()` calls use them; the Snap options spec now covers popover, Datasets group, Settings, greyed out, Escape and outside click; project-file spec checks `aria-pressed`.
- Not done, out of scope: desktop (ticket 05). Slint `@image-url` use of the icons is not exercised here.


Parent acceptance (review policy risk: web UI only, no public API/security; verification passing: build, Vitest 43, Playwright 83/2 skipped pre-existing): parent inspected the file list and icons. Decisions: mode tooltips name only (modes have no shortcut; grill says shortcuts unchanged); Datasets snap boxes get testids datasets-snap-lines/markers; Toolbar disabled with no Project open. Accepted.

## Blockers / Challenges

None. One TS fix on the way (`HTMLElement.hidden` is `boolean | string` in this TypeScript, so `setOpen` compares with `=== false`). jsdom renders the inlined SVG's whitespace into `textContent`, so the icon-only assertions `trim()`.

## Commits

- 054a4b5 feat: one icon Toolbar on the web page with a Snap split button (ticket 04)

## Time Spent

9m (ticket-start.js to ticket-complete.js)
