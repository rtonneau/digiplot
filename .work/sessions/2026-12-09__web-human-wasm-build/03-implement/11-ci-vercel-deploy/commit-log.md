# Ticket 11: ci-vercel-deploy

**Status:** ✅ Done

## Local Test Result

Parent-adjusted run (no Go/Docker/wasm-pack locally):
- Both workflows parsed with node (yaml package, in .scratch): ci.yml (jobs workflows, desktop, web, perf) and web-deploy.yml (job deploy, 12 steps) parse with no errors, every step has uses or run (evidence/yaml-check.txt). actionlint itself is NOT run locally; it runs in CI (job "workflows", docker://rhysd/actionlint:1.7.7) on the PR.
- `cd web && npm run build`: tsc and vite build pass; dist holds index.html and assets/digiplot_wasm_bg-*.wasm (evidence/11-build-e2e-prod.txt).
- `npm run e2e:prod` (new smoke check of the production build via vite preview, no test hook): 1 passed in Chromium.
- `npx vercel@68.9.0 build --yes` from the repo root: "Build completed successfully." (the machine was already linked to the project digiplot; it wrote .vercel/project.json, now gitignored). .vercel/output/static holds index.html and assets/digiplot_wasm_bg-BfJO0FsS.wasm; .vercel/output/config.json carries Content-Type application/wasm for .wasm and Cache-Control public, max-age=31536000, immutable for /assets/* (evidence/11-vercel-build.txt).
- vercel.json parses as JSON. Not run: the CI jobs themselves, the live deploy (needs the three repo secrets, set by the parent), Playwright firefox/webkit (suites unchanged).

## Review Notes

Criteria: ci.yml (Windows: fmt, clippy, test, core no-default-features native tests, wasm32 build and clippy of core, clippy of digiplot-wasm for wasm32; Ubuntu: wasm-bindgen-cli version check against Cargo.lock, build-wasm.sh, Node binding test, npm ci, npm run licences with cargo-about 0.9.3, build, Vitest, prod smoke, Playwright chromium/firefox/webkit with retries 1 on CI, perf only via workflow_dispatch input, report only). web-deploy.yml: gate step skips with a ::notice when VERCEL_* are empty (covers fork PRs), preview on PRs with an updating PR comment (pull-requests: write), --prod on push to main, Vercel CLI pinned to 68.9.0. Actions pinned by major tag. vercel.json: framework null, buildCommand "", outputDirectory web/dist, wasm content type, immutable /assets/*, no functions. docs/web.md written, README links it.
Deviations from the ticket text (per parent note): no wasm-pack; "clippy and tests for wasm32" is build and clippy for wasm32 plus native tests with --no-default-features (tests cannot run on wasm32-unknown-unknown without a runner). Extras: web/playwright.prod.config.ts, web/e2e-prod/smoke.spec.ts, npm script e2e:prod, process declaration in web/e2e/node-shims.d.ts, retries on CI in playwright.config.ts, /.vercel/ in .gitignore. Caveats: wasm-bindgen-cli and cargo-about are installed with cargo install (slow first run, cached after); vercel.json also sets installCommand "" so Vercel runs no npm install. Workflows are untested on GitHub until the PR runs.

## Blockers / Challenges

None. A first tsc failure (process not declared, no @types/node) was fixed in e2e/node-shims.d.ts.

## Commits

- f85f19d ci: GitHub Actions CI and Vercel prebuilt deploy, vercel.json, docs/web.md (ticket 11)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
