# Ticket 01: core-pick-colour-match

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: exit 0, no fmt diff, no clippy warnings; digiplot 110 passed, digiplot-core 559 passed, other suites passed (output in .scratch/tests/2026-12-10__marker-points-snap-empty-and-right-panel-nav/evidence/01-verify.txt).
Also: `scripts/build-wasm.sh` then `node --test` in crates/digiplot-wasm/tests-node: 23 pass; `npx playwright test --project=chromium` in web: 21 passed before adding the new e2e, the calibrate-and-pick spec 7 passed after; `npx vitest run`: 20 passed; `tsc --noEmit` clean. Firefox and WebKit e2e not run.

## Review Notes

Core (editor/mod.rs): new `PickRefusal` (NoMatch, OptionsOff, NoColour) with `message()` (each ends "or hold Alt to place freely."), `Action::PickRefused { reason }`, `resolve_point_click`. `snap_point_action` resolves only `AddPoint`; `MovePoint` passes through. `snap_point` no longer tries Grid (forces grid off; Calibration keeps `snap_calibration`/`snap_to_line`). `moving_point_snapped(drag)` now returns the pointer position with kind None. `point_snap_preview` never shows Grid. `PICK_HINT`, docs, the Click (Pick) shortcut help, desktop Snap tooltip + Settings text, web Snap/Grid tooltips updated. Desktop and wasm `apply` show the refusal as an error. Tests: core tests for blank area, far colour, both options off, no colour, Alt, Snap off, Grid ignored, drag unsnapped, preview no Grid, messages; desktop, node and e2e tests updated/added.
Behaviour to note: a click with no active Dataset still passes through (the add creates the Dataset, with no colour), so the next Snap-on click on it is refused as NoColour. Existing node test "cancelled press" and the e2e pick helper therefore turn Snap off. README.md lines ~77-88 still describe Grid for Points; it is outside this ticket's file list.

## Blockers / Challenges

None

## Commits

- 6dc2401 feat(pick): clicks need a Dataset colour match, Grid for Calibration only, Point drags unsnapped (ticket 01)

## Time Spent

8m (ticket-start.js to ticket-complete.js)
