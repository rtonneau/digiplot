# Ticket 03: web-snap-options

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `web/src/settings.ts` has `snapGrid` (default true), `snapLines` (default false) and `snapMarkers` (default true). Old stored settings load with these and keep `snap` (Vitest).
- [ ] The binding has `setSnapOptions(grid, lines, markers)`, used by every snap call. The scene's `snapPreview` reports the Grid kinds in Pick mode, and `web/src/wasm.ts` types it.
- [ ] The toolbar shows three checkboxes (Grid, Lines, Markers) next to Snap, and the Settings dialog shows the same rows. Changing one saves it and calls the binding.
- [ ] `web/src/canvas.ts` draws the Grid preview kinds in Pick mode.
- [ ] The Snap tooltip and help texts describe the options.
- [ ] The binding node tests cover `setSnapOptions` (Markers only, Lines only on an empty circle, Grid for Points). The e2e tests that relied on curve snap turn Lines on.

**Files to Touch:**
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-wasm/tests-node/binding.test.mjs`
- `web/src/settings.ts`
- `web/src/settings.test.ts`
- `web/src/main.ts`
- `web/src/wasm.ts`
- `web/src/canvas.ts`
- `web/e2e/calibrate-and-pick.spec.ts`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/ && cd web && npm test
```

Expected:
Rust checks pass, the wasm package builds, the binding node tests pass and Vitest passes.

**Notes:**

The Playwright e2e run is optional locally (CI runs it). If you run it: `cd web && npx playwright test calibrate-and-pick`. The existing `setSnap` and `snapBox` wiring in `web/src/main.ts` and the `setting-snap` row in `settings.ts` are the pattern. Use test ids `snap-grid`, `snap-lines`, `snap-markers` and `setting-snap-grid` etc.
