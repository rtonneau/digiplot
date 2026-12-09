# Ticket 11: ci-vercel-deploy

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `.github/workflows/ci.yml` runs on PRs and `main` with a Windows runner for the workspace checks and an Ubuntu runner for the web. It runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, the no-default-features core build, clippy and tests for wasm32, wasm-pack, the Node binding test, `npm ci`, `npm run licences`, the web build, Vitest and Playwright in all three engines
- [ ] `.github/workflows/web-deploy.yml` builds `web/dist` and runs `vercel pull`, `vercel build --prebuilt`-ready output and `vercel deploy --prebuilt`: a preview on same-repo PRs, commented on the PR (`pull-requests: write`), and `--prod` on `main`. When the secrets are missing (including fork PRs) it skips with a notice instead of failing
- [ ] Action versions are pinned. wasm-pack is pinned, and wasm-bindgen-cli matches the `wasm-bindgen` version in `Cargo.lock`
- [ ] `vercel.json` sets `"framework": null`, `"buildCommand": ""`, `"outputDirectory": "web/dist"`, `application/wasm` for `.wasm`, and immutable cache headers for `/assets/*`. No serverless functions
- [ ] `docs/web.md` covers scope, exclusions, local dev, the Vercel setup (create the project, add the three secrets) and the recommended by-hand Safari check. `README.md` links it

**Files to Touch:**
- `.github/workflows/ci.yml`
- `.github/workflows/web-deploy.yml`
- `vercel.json`
- `docs/web.md`
- `README.md`

**Verification Step:**

Run:
```bash
set -o pipefail && go run github.com/rhysd/actionlint/cmd/actionlint@latest .github/workflows/*.yml && cd web && npm run build && cd .. && npx --yes vercel@latest build --yes && test -f .vercel/output/static/index.html && ls .vercel/output/static/assets/*.wasm
```

Expected:
actionlint prints nothing; vercel build exits 0 and the static output holds index.html and the .wasm. If vercel build needs `vercel link`, the ticket reports it blocked on the user's Vercel project instead of passing

**Notes:**

The live deploy needs the user's Vercel project and secrets. Report it as pending, not done. If Go isn't installed locally, run actionlint through its Docker image or the release binary.
