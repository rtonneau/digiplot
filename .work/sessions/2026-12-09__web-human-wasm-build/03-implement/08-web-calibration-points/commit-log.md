# Ticket 08: web-calibration-points

**Status:** ✅ Done

## Local Test Result

Ran (wasm-pack replaced by build-wasm.sh, per the parent note): `bash scripts/build-wasm.sh && cd web && npm run build && npm test && npx playwright test`. Result: build ok; Vitest 2 files, 12 tests passed (includes the new shortcuts.test.ts); Playwright 28 passed, 2 skipped (the Chromium-only clipboard test in Firefox and WebKit, from ticket 07) in chromium, firefox and webkit, including the byte-identical WPD JSON check against `format-1/golden/fig-1.wpd.json` in all three engines. Also: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` clean; `node --test crates/digiplot-wasm/tests-node/` 21 passed. Output: `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/ticket-08-verify.txt`.

## Review Notes

Review rounds: 0 (implementer self-check only).
- Calibration criterion: panel (calibration.ts) with the four typed values, Apply, Recalibrate, Shared origin (three clicks, e2e), Rotation correction, X/Y log10, status from core; Esc step-back, cross drag and Recalibrate covered in e2e; Snap checkbox (Alt places freely, forwarded by pointerMove); hint line from the binding.
- Datasets/Points criterion: datasets.ts (add with a required name, rename, presets or hex colour, delete, active), points-table.ts (computed values from `pointRows()`, click to select, Delete point), click/drag/arrow-key nudge/Delete tested; cursor readout from core's `readout_text`.
- Undo/redo via the toolbar and Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z (shortcuts.ts, shortcuts.test.ts); Loupe at 2x/4x/8x drawn from the binding's `loupe()` (loupe.ts); help panel lists `shortcutHelp()`.
- e2e: golden download byte for byte; undo/redo round-trips the drawn scene (Points, crosses, view).
- Changes beyond the listed files: `crates/digiplot-wasm/src/lib.rs` gained `modeHint(mode)` (the desktop's hint texts; Calibrate's is core's constant) and `readout()` (core's `readout_text`), since the binding had no cursor readout or non-Calibrate hints; the `addDataset` doc comment now says a blank name is refused (it claimed the next free name). Also `web/e2e/node-shims.d.ts` (types for node:fs/node:path, no @types/node), `web/src/style.css`, and a minimal "Export JSON" toolbar button in main.ts that the e2e needs to download the WPD JSON (ticket 10 replaces it with the full Export). Removed the Apply disabled state so core's refusal message is visible.
- The e2e sizes the window so the fit zoom is exactly 4 with whole-pixel offsets: the fixture's Points sit on quarter pixels and the 6-significant-digit export is byte-exact only if the click lands exactly (a fractional real mouse position was off by about 1e-6 image px and flipped a rounding digit in Chromium). The hint line has a fixed height so the stage size does not change with the mode.

## Blockers / Challenges

- Float32 mouse coordinates broke byte equality (value 3.39285 instead of 3.39286); solved by the exact-zoom window sizing above.
- `Add` dataset: the binding refuses a blank name (desktop requires a typed name), so the panel has a "New Dataset name" field.
- No wasm-pack: used scripts/build-wasm.sh. Playwright with 10 workers once timed out loading the wasm in a cold Vite server (a single flake, not reproduced in the final full runs).

## Commits

- f778a0d feat(web): calibration, Datasets and Points, undo/redo, Loupe, shortcuts; golden WPD e2e (ticket 08)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
