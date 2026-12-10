# Ticket 06: web-build-date

**Model:** fast
**Effort:** low

**Acceptance Criteria:**
- [ ] `vite.config.ts` defines `__BUILD_DATE__` (ISO UTC, set when the build or dev server starts), declared for TypeScript.
- [ ] The About dialog shows "digiplot <version> · built YYYY-MM-DD HH:MM UTC" (testid `about-version`).
- [ ] The Start page shows a small grey footer line with the same build text (testid `build-date`).
- [ ] `vitest.config.ts` defines `__BUILD_DATE__` too (a fixed test value), so Vitest asserts the formatted About and Start page text; Playwright (dev server) asserts a `built 20…` text in both.

**Files to Touch:**
- `web/vite.config.ts`
- `web/vitest.config.ts`
- `web/src/about.ts`
- `web/src/start-page.ts`
- `web/src/style.css`
- `web/src/vite-env.d.ts`
- `web/e2e/open-image.spec.ts`

**Verification Step:**

Run:
```bash
cd web && npm run build && npm test && npx playwright test open-image
```

Expected:
The build succeeds; tests pass and find a `built 20…` text in About and on the Start page.

**Notes:**

Define `__BUILD_DATE__` in both Vite and Vitest configs; no runtime fallback. Format the date in UTC so it does not depend on the viewer's time zone.
