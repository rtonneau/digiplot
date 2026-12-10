# Ticket 03: figure-side-panel

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] Core `SidePanel` has `Figure` right after `Project`, with `index`/`from_index` updated. Entering Crop mode opens Figure, as entering Calibrate opens Calibration, and `STARTUP` stays Calibration.
- [ ] The web side bar and the desktop side toolbar show a Figure item (glyph and tooltip "Figure: Crop, Clear crop, Fit") between Project and Calibration. Its panel holds Crop (mode button, testid `mode-crop`), Clear crop and Fit (testids kept or added: `clear-crop`, `fit`).
- [ ] Crop, Clear crop and Fit are gone from the web toolbar and from the desktop mode row, and the web toolbar's Open Project file… button is removed (its `open-project` testid moves to the Project panel button, so no two elements share it).
- [ ] The web Project panel has an "Open Project file…" button (testid `open-project`) that opens the project file picker.
- [ ] The side-bar tests (Rust `side_panel_after_click`, Vitest `side-bar.test.ts`) cover the Figure item and the Crop→Figure rule. The core tests that hard-code indices (`STARTUP` index, the out-of-range `from_index`, `ALL_PANELS` length) are updated.
- [ ] A desktop App test clicks each side index and asserts the panel shown, so the Slint index shift is covered.

**Files to Touch:**
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/ui/app.slint`
- `web/src/side-bar.ts`
- `web/src/side-bar.test.ts`
- `web/src/main.ts`
- `web/src/figures.ts`
- `web/src/figure-panel.ts`
- `web/e2e/side.ts`
- `web/e2e/*.spec.ts`

**Verification Step:**

Run:
```bash
cargo test && bash scripts/build-wasm.sh && cd web && npm test && npx playwright test
```

Expected:
All Rust tests, Vitest and Playwright (Chromium, Firefox, WebKit) pass; specs that used `mode-crop` or the toolbar's `open-project` first open the Figure or Project panel through a helper in `web/e2e/side.ts`.

**Notes:**

Every hard-coded side-panel index in `app.slint` (`root.side-panel == N`, `side-panel-click(N)`) shifts by one after Project. Grep for them all. The web `afterMode` mirrors core: add the Crop rule there too. The Figure panel is a small new web module, `web/src/figure-panel.ts` (Crop, Clear crop, Fit buttons with an `update()` that disables Clear crop when there is no crop); keep it thin. Mention the Figure item in the desktop Shortcuts/help text if it names the side items.
