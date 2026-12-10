# Ticket 06: web-build-date

**Status:** ✅ Done

## Local Test Result

`cd web && npx tsc --noEmit && npm run build && npm test && npx playwright test open-image project-file` → exit 0: tsc clean, build ok, Vitest 45/45 (7 files), Playwright 28 passed, 2 skipped (pre-existing clipboard paste skips). Output: .scratch/tests/2026-12-10__web-toolbar-refactor-marker-fix/evidence/06-verify.txt

## Review Notes

Inline (base 6fb2c41f330019bc0f359c0b0b486152ed9efb73; pre-existing changes only gps session state). `__BUILD_DATE__` defined in vite.config.ts (ISO now) and vitest.config.ts (fixed value); `web/src/build-info.ts` formats it in UTC and declares the global (no vite-env.d.ts needed). About: "digiplot <version> · built …"; Start page footer testid `build-date`. Vitest checks the formatting and the footer; Playwright checks the dev-server footer and About text. All criteria met.

## Blockers / Challenges

None

## Commits

- c5c780d feat: the web page shows its build date in About and on the Start page (ticket 06)

## Time Spent

2m (ticket-start.js to ticket-complete.js)
