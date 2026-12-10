# Ticket 04: marker-snap-and-mode

**Status:** ✅ Done

## Local Test Result

Command: `cargo build --workspace && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`

Result: exit 0. Workspace builds; every `test result` line is `ok` (digiplot-core lib 601 passed, 1 ignored, which includes the 14 new snap-on-list and Marker mode tests; digiplot 110 passed; integration tests all ok); clippy and `cargo fmt --check` print nothing. Full output: `.scratch/tests/2026-12-10__marker-list-clear-dataset/evidence/ticket04-verify.txt`. The web tests (`npm test`, Playwright) and the wasm node tests were not run: only two hint strings in `web/src/main.ts` changed and no test asserts them (grep).

## Review Notes

Parent: base c2f635ec842c28f1feeb7d0d47ffd64989df1914; working tree clean before the ticket; recovery passes used: 0.

- AC1: `snap_dataset_point` (the Dataset-aware entry; `snap_point` takes a colour, not a Dataset, so its signature and ~40 callers are unchanged) tries the nearest listed marker (detected then boxed; distance to the centre within `SNAP_RADIUS / zoom`, ties to the lower position) when Markers is on and `Dataset.markers` is `Some`. A list means no live detection (an empty list or a list holding only a removed position finds nothing); Lines and Grid run through `snap_point` with `markers` switched off, so they are unchanged. No list: live detection as before. Tests: boxed marker, removed marker ignored, live fallback, Lines/Grid unchanged, snap off/Alt/zoom, `snap_point_action`, `point_snap_preview`.
- AC2: `Mode::Marker`, `Drag::MarkerBox`, `Action::AddMarker { dataset, x, y, width, height }` (box top-left and size in image pixels, normalised for any drag direction; a zero width or height gives `Action::None`) and `Action::SelectMarker { dataset, marker }` (index into `MarkerList::listed`, hit within `HIT_RADIUS * marker_scale` on screen, active Dataset only). A drag that starts on a listed marker still draws a box. No active Dataset gives `Action::NoDataset`. Also `hit_marker` and `Drag::marker_box()` (the box for the later overlay). 10 unit tests.
- AC3: `mode_hint`/`ui_mode`/`state_mode` in `crates/digiplot/src/main.rs` and `mode_name`/`mode_from_name`/`mode_hint` in `crates/digiplot-wasm/src/lib.rs` handle Marker; `MARKER_HINT` (in core) says drag-a-box-to-add and click-to-select. Both `apply` matches ignore the two new Actions (no button yet; tickets 6 and 7).
- AC4: Marker-list wording added to `PICK_HINT`, the desktop Snap tooltip and a hint under the Snap options in Settings (`app.slint`), and the web `snap.title` and Markers option title (`web/src/main.ts`).
- Beyond the listed files: `crates/digiplot/ui/app.slint` (the Slint `Mode` enum needs a `marker` variant for `ui_mode` to be exhaustive, and the Snap help text lives there) and `web/src/main.ts` (the web hint strings). `crates/digiplot/src/state.rs` needed no change (it re-exports the editor glob). No Marker mode button was added.
- Fix after clippy: `Drag::marker_box()` returns `Option<(usize, [(f64, f64); 2])>` (type_complexity).

Parent acceptance: ticket review policy `risk` (no security/migration change; persisted state and Operations unchanged; verification seen passing), so assessed directly. Re-ran `cargo build --workspace`, full `cargo test` (all ok), clippy -D warnings, fmt --check, and web `npm test` (20 passed) since web/src/main.ts changed. Diff read against each criterion: list-first Markers snap with no live fallback when a list exists, Mode::Marker box/click actions, mode arms and hints in desktop and wasm, Snap help text. The out-of-list files (app.slint Mode variant, web/src/main.ts hints) are needed by the criteria. Accepted.

## Blockers / Challenges

- The ticket names `state_mode()` in main.rs, but the match that failed to compile was `ui_mode` (state to Slint); `state_mode` (Slint to state) only compiles with a Slint `Mode::marker`, hence the one-variant change in `app.slint`.
- `snap_point` itself was not given the list (it has no Dataset); the list is read in `snap_dataset_point`, which every Pick click, move and preview goes through.
- A bash command with a long inline python heredoc was refused by the tool (too long on Windows); the edits were applied from script files under the scratch dir.

## Commits

- 27caa92 feat: Snap onto the Marker list and Marker mode in the editor (ticket 04)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
