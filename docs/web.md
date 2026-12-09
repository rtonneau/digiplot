# digiplot on the web

A browser version of digiplot: the same model as the desktop app (`digiplot-core`, compiled to
WebAssembly through `crates/digiplot-wasm`) with a page in `web/`. Nothing is uploaded: the
image, the points and the Exports stay in the browser.

## Scope

Open an image (file, drop or paste), calibrate the axes, pick or Auto-trace points, use Trace
zones and Image colours, work in several tabs with undo and redo, and write the Exports (JSON,
CSV, Figures, Export all as a zip). A Project is saved and opened as a Project file (a zip of the
Project folder), the same layout the desktop app and LiterArthur read.

## Exclusions

- No Project folder on disk, no Recent Projects: the browser has no folder access to rely on.
- No Control port, no MCP server and no Agent view: they belong to the desktop app
  (`digiplot-core` features `control` and `agent`; the web build uses none of them).
- No accounts, no server and no serverless functions: the deploy is static files.

## Local development

Needs Rust with `rustup target add wasm32-unknown-unknown`, `wasm-bindgen-cli` at the version of
`wasm-bindgen` in `Cargo.lock` (`cargo install wasm-bindgen-cli --version 0.2.130 --locked`),
cargo-about (`cargo install cargo-about --version 0.9.3 --locked --features cli`) and Node 22.

```bash
bash scripts/build-wasm.sh        # crates/digiplot-wasm -> web/pkg
cd web
npm ci
npm run licences                  # web/public/licences-*.{html,txt}, needed by the build
npm run dev                       # http://localhost:5173
npm test                          # Vitest
npm run e2e                       # Playwright, dev server (chromium, firefox, webkit, perf)
npm run build                     # web/dist
npm run e2e:prod                  # smoke check of web/dist through `vite preview`
node --test ../crates/digiplot-wasm/tests-node/   # the binding, from the page's side
```

`npm run e2e` runs against the dev server because the test hook `window.__digiplot` exists only
there. The `perf` project compares Auto-trace with a native time taken on an idle machine, so it
is not a CI gate: run it by hand, or start the CI workflow manually with `perf` ticked, which
only reports.

## CI

`.github/workflows/ci.yml` runs on pull requests and on `main`:

- Windows: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, the
  `digiplot-core --no-default-features` tests and wasm32 build and clippy, and clippy of
  `digiplot-wasm` for wasm32.
- Ubuntu: the binding build, the Node binding test, `npm ci`, `npm run licences`, `npm run
  build`, Vitest, the production smoke check and Playwright in Chromium, Firefox and WebKit.
- actionlint on the workflows.

wasm-pack is not used (`scripts/build-wasm.sh` runs what it would). The CI pins
`wasm-bindgen-cli` to the `wasm-bindgen` version in `Cargo.lock` and fails if the two differ;
raise both together with `crates/digiplot-wasm/Cargo.toml`.

## Vercel

`vercel.json` serves `web/dist` as static files: no framework, no build command (the workflow
builds), `application/wasm` for `.wasm` and immutable caching for `/assets/*`.
`.github/workflows/web-deploy.yml` builds `web/dist`, then `vercel pull`, `vercel build` and
`vercel deploy --prebuilt`: a preview on a pull request from the same repository (its URL is
commented on the pull request) and production on `main`.

One-time setup:

1. Create a Vercel project named `digiplot`, framework **Other** (output `web/dist`). It may be
   linked to the GitHub repository: `vercel.json` sets `"git": {"deploymentEnabled": false}`,
   so Vercel never builds on a push. Only the workflow deploys, with prebuilt files, because
   Vercel's own build cannot compile the WASM.
2. Make the site public: new Vercel projects have Vercel Authentication on (Settings,
   Deployment Protection), which sends visitors to a Vercel login page. Turn it off, or set it
   to previews only, so the production URL is open to anyone.
3. Add three repository secrets (GitHub, Settings, Secrets and variables, Actions):
   `VERCEL_TOKEN` (a Vercel access token), `VERCEL_ORG_ID` (the team or account id) and
   `VERCEL_PROJECT_ID` (the project id, in the project's Settings or in `.vercel/project.json`
   after `vercel link`).

Without the secrets (before the setup, or on a pull request from a fork) the deploy job skips
with a notice and does not fail.

## Safari check

The suite runs WebKit, which is not Safari. Before announcing a version, open the preview URL
by hand in Safari (macOS, and iOS if colleagues use it): open an image, calibrate, pick a few
points, Auto-trace, save a Project file and reopen it, and download an Export.
