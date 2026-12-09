# Ticket 07: web-shell-canvas

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `web/` is a Vite + TypeScript app with Vitest (jsdom environment) and Playwright (Chromium, Firefox, WebKit). `npm run build` expects `web/pkg` from wasm-pack and produces `web/dist/`
- [ ] The shell has a toolbar, Tabs (new, switch, close with an unsaved-changes confirm) and a Start page with a drop zone, Open image, Paste and Open Project file. There is no Recent Projects
- [ ] Opening a PNG or JPEG by upload, paste or drop shows it on a `<canvas>` with zoom (wheel), pan, fit and crop drawing. The canvas backing store is scaled by `devicePixelRatio`
- [ ] `beforeunload` is armed exactly while a Tab has unsaved changes (Vitest in jsdom)
- [ ] Playwright e2e in all three engines: upload a fixture image → canvas shows it (pixel sample at the centre is not blank) → wheel zoom changes the scene zoom → drawing a crop sets the Crop region (read through a test hook) → paste a clipboard image (Chromium; skipped with a reason elsewhere) → synthetic drop opens it
- [ ] AGENTS.md's Layout lists `web/`

**Files to Touch:**
- `web/package.json`
- `web/package-lock.json`
- `web/vite.config.ts`
- `web/vitest.config.ts`
- `web/playwright.config.ts`
- `web/tsconfig.json`
- `web/index.html`
- `web/src/main.ts`
- `web/src/wasm.ts`
- `web/src/tabs.ts`
- `web/src/canvas.ts`
- `web/src/start-page.ts`
- `web/src/style.css`
- `web/src/tabs.test.ts`
- `web/e2e/open-image.spec.ts`
- `web/e2e/fixtures/`
- `AGENTS.md`
- `.gitignore`

**Verification Step:**

Run:
```bash
wasm-pack build crates/digiplot-wasm --target web --release --out-dir ../../web/pkg && cd web && npm ci && npx playwright install chromium firefox webkit && npm run build && npm test && npx playwright test
```

Expected:
build succeeds; Vitest passes; Playwright reports all tests passed in chromium, firefox and webkit (clipboard paste skipped where unsupported)

**Notes:**

Keep the TS thin, with all behaviour coming from the binding. Layout and wording follow `app.slint` so the two apps read the same. Expose a test hook (`window.__digiplot`) only in non-production builds.
