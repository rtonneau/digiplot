# Ticket 10: web-figures-export-projectfile

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] Figure tree: add (upload, paste or drop into the Project), rename, remove (core confirm text), switch, and the Shared metadata offer
- [ ] Metadata panel (Paper, Source, Record type, X condition, X unit, Y unit) using core's field rules
- [ ] Downloads: Export JSON, CSV (layout from settings) and Overlay PNG for the Figure, with names from `export_file_name`. Export all downloads one zip of the Project's exports, built by a core function added here and unit-tested
- [ ] Save Project file downloads `<name>.digiplot.zip` and the Tab becomes clean. Open Project file reopens it in a Tab
- [ ] Settings (theme, marker size, CSV layout, Snap) persist in `localStorage` (Vitest)
- [ ] About shows the version and the generated licence lists. `npm run licences` runs `cargo about generate about.hbs -o web/public/licences-rust.html -m crates/digiplot-wasm/Cargo.toml` and `npx license-checker-rseidelsohn --production --out web/public/licences-npm.txt`. The build fails if either file is missing
- [ ] Playwright e2e: a two-Figure Project round trip (save the Project file, reopen it, compare scene and exports) and Export all zip contents. A core test opens a Project file written by the wasm package and a folder zipped by an external tool (from 05)

**Files to Touch:**
- `web/src/figures.ts`
- `web/src/metadata.ts`
- `web/src/export.ts`
- `web/src/project-file.ts`
- `web/src/settings.ts`
- `web/src/settings.test.ts`
- `web/src/about.ts`
- `web/src/main.ts`
- `web/package.json`
- `web/e2e/project-file.spec.ts`
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-core/src/export.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core --no-default-features && wasm-pack build crates/digiplot-wasm --target web --release --out-dir ../../web/pkg && cd web && npm run licences && npm run build && npm test && npx playwright test
```

Expected:
core tests pass; licence files written; build succeeds; Vitest and Playwright pass in all three engines

**Notes:**

Desktop interop is covered by the core Project file tests (05 and here). A by-hand open of a web-saved Project file in the desktop app is still noted in the commit log.
