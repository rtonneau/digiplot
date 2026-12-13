# digiplot

Rust figure digitiser: calibrate a plot's axes on an image, pick curve points, export them.
Standalone, and the digitisation tool of Merlit
(`${DEV_DIR}/LITERATURE/Merlit`).

## Layout

- Cargo workspace, edition 2024. `crates/digiplot-core` (library: model and export, no UI
  dependency) and `crates/digiplot` (the application binary).
- `crates/digiplot-mcp`: the MCP server binary, headless or `--connect` to a window started with
  `--control`. `docs/mcp.md` describes its modes, tools and workflow.
- `crates/digiplot-wasm`: the web page's model, `digiplot-core`'s editor behind wasm-bindgen (no
  behaviour of its own; `default-features = false`). `scripts/build-wasm.sh` builds it into
  `web/pkg` (build output, gitignored); `crates/digiplot-wasm/tests-node/` tests that package
  with `node --test` (build first).
- `web/`: the web page (Vite + TypeScript: toolbar, Tabs, Start page, canvas), thin over the
  binding in `web/pkg`. `npm run build` -> `web/dist/`, `npm test` (Vitest, jsdom), `npx playwright
  test` (Chromium, Firefox, WebKit; against the dev server, where `window.__digiplot` is the test
  hook, absent from production builds).
- `docs/merlit-interface.md`: what Merlit needs from digiplot. Read it before any
  change to the export format, calibration or point model.
- `scripts/package-windows.ps1`, `packaging/` (START-HERE.txt, release notes per version),
  `about.toml` and `about.hbs` (licence notices): the Windows Package colleagues get from Teams.
  `docs/release.md` is the release checklist.
- `.work/`: grill-plan-ship sessions (`/gps`).

## Rules

- Keep every Merlit-facing behaviour in `digiplot-core`, so the base can later link it or
  call the binary without the UI.
- The export must stay readable by Merlit's importer as it is today (the WebPlotDigitizer
  JSON subset of the interface doc). A format change there is a change in both repositories.
- Never write into a Merlit Data root or repository from here, except through its own `merlit`
  command. Its rules (`AGENTS.md` there) decide what may be written.
- Before claiming work is done: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.
