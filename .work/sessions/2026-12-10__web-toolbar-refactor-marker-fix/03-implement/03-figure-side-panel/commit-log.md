# Ticket 03: figure-side-panel

**Status:** ✅ Done

## Local Test Result

`cargo test && bash scripts/build-wasm.sh && cd web && npm test && npx playwright test`, run as its parts:
- `cargo test`: all pass (digiplot 125 incl. new `a_click_on_each_side_index_shows_that_panel`, core 609 incl. `side_panel_follows_crop_and_calibrate_modes`, mcp/wasm suites).
- `bash scripts/build-wasm.sh`: built.
- `npm test` (Vitest): 5 files, 34 tests passed.
- `npx playwright test`: 83 passed, 2 skipped (pre-existing skips), Chromium, Firefox, WebKit and perf.
- Also: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `npx tsc --noEmit` clean.

## Review Notes
Parent: base 4a28347e8fe5c92b8aed38ddad24b66412904701; pre-existing changes: only gps session state, owned by the scripts. Mode: delegate.

Implementer pass against the ACs: (1) core `SidePanel::Figure` after Project, indexes 0..5, STARTUP stays Calibration (index 2), new core `side_panel_after_mode` (Crop opens Figure, Calibrate opens Calibration) wired into desktop `set_mode`; (2) Figure item in `app.slint` and `side-bar.ts` with tooltip "Figure: Crop, Clear crop, Fit", panel in both (`web/src/figure-panel.ts`, testids `mode-crop`, `clear-crop`, `fit`); (3) Crop/Clear crop/Fit removed from the web toolbar and desktop mode row, toolbar `open-project` removed; (4) Open Project file button (testid `open-project`) in the web Project group; (5) tests updated in core, `side-bar.test.ts`; (6) desktop App test `a_click_on_each_side_index_shows_that_panel` clicks each index and also checks the slint SideItem/panel indexes by `include_str!`. Specs using `mode-crop`, `Fit`, `open-project` now open the panel through `openPanel` (`side.ts` gained `figure`); open-image spec also covers Clear crop. README lines for Crop/Fit name the Figure panel.
Note: desktop entering Calibrate now opens the Calibration panel (it did not before; the web already did).


Parent acceptance (review policy risk: no public API/security/persisted state — side-panel index is not saved in settings; automated verification passing): parent inspected the diff. Open Project file… is in the web Project group only (testid unique). Accepted extras: desktop Calibrate now opens Calibration (matches web and core rule), README two lines. Gap: Slint window not driven by tests (index test reads app.slint).

## Blockers / Challenges

None. Shortcut: Clear crop's enabled state reads `editor.scene().crop` (no `hasCrop` in the binding's ProjectInfo, whose crate is outside this ticket); add the field if a refresh ever gets slow.

## Commits

- a645e07 feat: Figure side item holds Crop, Clear crop and Fit (ticket 03)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
