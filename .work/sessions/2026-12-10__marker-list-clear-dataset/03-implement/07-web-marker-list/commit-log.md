# Ticket 07: web-marker-list

**Status:** ✅ Done

## Local Test Result

Verification Step, run as `.scratch/tests/2026-12-10__marker-list-clear-dataset/verify07.sh` (log: `.scratch/tests/2026-12-10__marker-list-clear-dataset/evidence/verify07.log`):
`cargo clippy --all-targets -- -D warnings && cargo fmt --check && bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/ && cd web && npm test && npm run build && npx playwright test`

- clippy, fmt: nothing reported. wasm package built.
- `node --test`: 26 pass, 0 fail (3 new tests: Marker list operations, Marker mode box and click, Pick snap onto a listed marker; the existing modes test now includes `marker`).
- `npm test` (Vitest): 4 files, 27 tests pass (7 new in `web/src/markers.test.ts`). `npm run build`: ok.
- `npx playwright test`, first run: 69 passed, 2 skipped, 1 failed: `[webkit] autotrace.spec.ts "without zones the trace covers the whole curve"` timed out on a click of `mode-calibrate`. Not in the new code: a re-run of `autotrace.spec.ts` on webkit then failed `"zones limit Auto-trace ..."` 6 of 6 times in isolation, and the same test fails 2 of 3 times on an untouched copy of HEAD (built into `.scratch/base`, since removed). So webkit's autotrace specs are flaky on this machine, independent of this ticket.
- `npx playwright test`, second full run: 71 passed, 2 skipped (the clipboard-paste test, skipped on Firefox and WebKit as before; the perf spec ran and passed), 0 failed, in Chromium, Firefox and WebKit. Both new specs (`markers.spec.ts`: Detect/row pan/Ctrl+click/Remove/box/canvas click/Undo/Add as Points, and Pick snap onto a listed marker) pass in all three.

## Review Notes

Parent: base c3d8e2b013d6ce930aa9f8d698e36872d74ac240; working tree clean before the ticket; recovery passes used: 0.

Implementer notes (no review round yet):

- AC1 (binding): `crates/digiplot-wasm/src/lib.rs` now has `markers()` (the panel: view flag, title, Add label, can-add/can-remove, rows `{index, x, y, kind, selected}`), `setMarkersView`, `detectMarkers`, `addMarker`, `markersToPoints`, `removeMarkers`, `selectMarker(row, ctrl)` (selects and pans the row's marker to the canvas centre), `Mode::Marker` (`setMode("marker")` shows the Markers view; the two Actions are applied: `AddMarker` adds or selects, `SelectMarker` selects), and `scene().markers` and `scene().markerDrag`. Every list change goes through `apply_with_image` on the tab's History (one undo step; Remove is one per marker, as on the desktop); Undo and Redo drop the marker selection.
- AC2 (web): Points | Markers toggle (`view-points`, `view-markers`) in `points-table.ts`; the Markers view is the new `web/src/markers.ts` (Detect, table #/x/y/kind, "Add all N / Add K selected as Points", Remove, row click, Ctrl or Meta click toggles); a Marker button in the mode toolbar; `canvas.ts` draws listed markers as small squares in the Dataset colour (12 px active, 10 px others, white edge) with a black plus amber frame when selected, and the dashed Marker box while dragging.
- AC3: all Operations go through the binding's History (checked in the node test by Undo and Redo of Detect, Remove, Add as Points, boxing).
- AC4: Vitest `web/src/markers.test.ts` (rendering, selection, Add, Remove, boxed kind, toggle, Marker mode). Playwright `web/e2e/markers.spec.ts` with the new fixture `web/e2e/fixtures/markers.png` (400 x 300, five open rings in #e6194b): Detect, boxing (Remove a ring, box it, it comes back as `boxed`), a listed marker clicked on the canvas, Pick snapping onto a listed marker.
- AC5: three node tests added (see above).
- Changed after finding it: `MarkersView.update()` keeps the row elements when the rows are unchanged. The page refreshes on every keydown, so a Playwright Ctrl+click replaced the row under the pointer forever (the click never landed); a real held Ctrl would have done the same between mouse down and up.
- Duplication to note for the parent: the desktop's `MarkerSelection`, `marker_rows`, `markers_add_text`, `markers_title` and `centre_on` live in `crates/digiplot/src/state.rs` (the app crate), which the wasm crate cannot use, so the binding re-implements them (about 100 lines in `lib.rs`; Rust unit tests of them stay on the desktop side, the binding ones are covered by the node tests). Moving them into `digiplot-core::editor` would remove the copy; I left core and the desktop crate alone (outside this ticket's files).
- Not done: the Settings marker size factor does not scale the listed squares (the web canvas does not scale Points either).

Parent acceptance: ticket review policy `risk` (web UI and its wasm binding; no security, migration or public-API change), assessed directly. Re-ran clippy -D warnings, fmt --check, build-wasm.sh, `node --test` (26 pass), Vitest (27 passed), `tsc --noEmit`, and Playwright markers + clear-points specs in all three browsers (9 passed). The implementer's full Playwright run passed once clean (71 passed, 2 skipped). One WebKit autotrace test is flaky on untouched HEAD too, so it predates this session. Noted for later: about 100 lines of marker selection logic are duplicated between the desktop state.rs and the wasm binding; they could move into digiplot-core::editor. Accepted.

## Blockers / Challenges

- The Ctrl+click and page-refresh interaction above (fixed in `markers.ts`).
- Webkit autotrace specs are flaky on this machine (see Local Test Result); the first full Playwright run had one such failure, the second run was clean.
- `build-wasm.sh` ignores `CARGO_TARGET_DIR`, so the untouched-HEAD comparison needed a manual `wasm-bindgen` call; no effect on the ticket.

## Commits

- ef02856 feat: web Markers view, Marker mode and canvas markers (ticket 07)

## Time Spent

21m (ticket-start.js to ticket-complete.js)
