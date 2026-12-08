# Ticket 02: dataset-colour

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: exit 0. digiplot-core lib 75 passed, digiplot bin 36 passed, literarthur_import fixture_is_current passed (output in .scratch/tests/2026-12-07__zoom-calibration-colors/02-verify.txt). Also `LITERARTHUR_BIN=$(which literarthur) cargo test -p digiplot-core --test literarthur_import -- --ignored`: literarthur_imports_the_fixture passed (the real importer accepts the export with colorRGB).

## Review Notes

Parent: base beb82bab0884f82183f5ff00139fc1fff568f269; pre-existing changes: only gps session state under .work/ (parent-owned).

- Dataset.colour (Option, serde default); Project::open calls fill_missing_colours (PALETTE[index % 8]); tests: project::missing_colours_are_filled_by_index, io::opening_an_older_project_fills_the_colours.
- Project::set_dataset_colour refuses an out-of-range index; undo tested through History::edit.
- add_dataset picks the first unused palette colour, else cycles by Dataset count; delete keeps the others' colours (test).
- Overlay markers, lines, legend read the stored colour (Project::colour_of, palette fallback); test markers_and_legend_use_the_stored_colour. dataset_colour(index) kept as palette lookup.
- Export writes `"colorRGB": [r, g, b, 255]` after `axesName`. WPD shape VERIFIED from source (automeris-io/WebPlotDigitizer master): javascript/core/color.js `serialize()` returns `[this._r, this._g, this._b, this._a]` (a defaults to 255); javascript/core/plotData.js `dsData.colorRGB = ds.colorRGB.serialize();` and on load reads `dsData.colorRGB[0..2]`. Fixture tests/fixtures/fig-1.json re-blessed (two colorRGB lines added; H2O2 given a custom colour to prove the stored colour flows).
- docs/literarthur-interface.md notes colorRGB is written and ignored by the importer.
- UI: main.rs `colour(p, index)` now reads the stored colour for canvas markers and the Dataset list (no Slint change needed). Not exercised visually.

Parent review (fresh reviewer, sonnet/medium, base beb82ba): no findings. Gaps it named are closed by the parent: chained fmt && clippy && test exit 0 (evidence/ticket02-verify-parent.txt); the real importer test `literarthur_imports_the_fixture` passed when the parent ran it with literarthur on PATH; the colorRGB shape was verified by the implementer from the WPD source (color.js serialize, plotData.js).
Accepted: all acceptance criteria met; the UI colour use was checked by code review only.

## Blockers / Challenges

None. One of my own new tests had a wrong expectation about cycling (dataset 8 holds PALETTE[0]) and was fixed. Left as-is: lib.rs unchanged (no new export needed).

## Commits

- 1d8a980 feat(core): stored dataset colour in project, overlay and export colorRGB (ticket 02)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
