# Ticket 10: web-figures-export-projectfile

**Status:** ✅ Done

## Local Test Result

Verification Step, with `bash scripts/build-wasm.sh` in place of wasm-pack:
- `cargo test -p digiplot-core --no-default-features`: 408 lib tests + integration tests pass (new: `export_all_zip_holds_the_files_of_export_all_bytes_at_its_top_level`, `a_project_file_saved_by_a_session_reopens_with_the_same_project_and_exports`; the external-tool zip tests from 05 still pass).
- `cargo test --workspace`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: pass.
- `bash scripts/build-wasm.sh`: ok. `cd web && npm run licences`: writes `public/licences-rust.html` (75 KB) and `public/licences-npm.txt`. `npm run build`: ok; with `licences-npm.txt` moved away it stops with "Missing public/licences-npm.txt: run npm run licences".
- `npm test`: 19 Vitest tests pass (7 new in settings.test.ts).
- `npx playwright test` (chromium, firefox, webkit and perf): 59 passed, 2 skipped (the two existing browser-specific `test.skip`s). Output kept in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/ticket10-playwright.txt`. New spec `web/e2e/project-file.spec.ts` (5 tests x 3 engines): two-Figure Project save/reopen with equal scene, metadata, datasets and exports; Export all zip contents (6 files, flat names, first Figure's bytes equal its own Export); Export JSON/CSV/Overlay names; Figure tree (rename, switch, remove with core question, Shared metadata offer); Settings persistence across reload, About version and licence links.

## Review Notes

Review rounds: 0 (implementer self-check only). Against the criteria:
- Figure tree, metadata, Shared offer: `figures.ts`, `metadata.ts` (core rules and wording via the binding; remove question from new `removeFigureMessage`). Add by upload (Figures panel), paste and drop (drop over an open Project now adds a Figure, on the Start page it opens a Project).
- Downloads: `export.ts` (JSON, CSV, Overlay buttons; names come from the binding's `exportFigure`). Export all: new core `export_all_zip` / `export_all_zip_name` (unit-tested) and binding `exportAllZip`. Old toolbar "Export JSON" removed; the Export panel button keeps testid `export-json`, so the golden e2e still passes.
- Project file: `project-file.ts`; Save stays on the toolbar (and Ctrl+S), Open Project file added to the toolbar while a Project is open. Tab is clean after Save (e2e).
- Settings in `settings.ts` with a Settings dialog (theme, marker size, CSV layout, Snap); the options-bar Snap box shares the setting.
- About: `about.ts` (version from new binding `version()`, links to both licence lists). `npm run licences` and `check-licences` (run by `build`).
- Core test of a Project file written the way the binding writes it (Session save then `to_zip`) added to `crates/digiplot-core/tests/project_zip.rs`, beside the existing external-tool zip tests.
- Deviations: `npm run licences` runs from web/, so paths are `../about.hbs`, `-c ../about.toml --locked`, `-m ../crates/digiplot-wasm/Cargo.toml`, output `public/...`; the two generated files are git-ignored. `license-checker-rseidelsohn` added as a devDependency (package-lock grows). Also touched, outside the ticket's file list: `crates/digiplot-core/src/lib.rs` (re-exports), `crates/digiplot-core/tests/project_zip.rs`, `web/src/wasm.ts` (types), `web/src/style.css`, `web/e2e/node-shims.d.ts`, `.gitignore`.
- Not done: the by-hand open of a web-saved Project file in the desktop app (noted in the ticket); the real desktop-written Project file from the attachments was not added as a fixture.

## Blockers / Challenges

- The generated `licences-rust.html` comes from the shared `about.hbs`, which carries the Slint licence text unconditionally, so the web list still contains a Slint section although the web build has no Slint. Left as is (template shared with the desktop package); the parent may want a template split.
- `npm run licences` for the web package lists only the root package (no runtime npm dependencies); `npm audit` reports a moderate issue in the devDependency chain of license-checker-rseidelsohn (glob/minimatch), dev-only.
- jsdom under this Node has no usable `localStorage.clear`, so the default-storage Vitest uses a stubbed global `localStorage`.
- My first Python edit rewrote `main.ts` in cp1252 and broke two `…` characters; fixed to UTF-8 before any run that counted.

## Commits

- e984d30 feat(web): Figures, metadata, exports and Export all zip, Project file save/open, settings, About with licences (ticket 10)

## Time Spent

14m (ticket-start.js to ticket-complete.js)
