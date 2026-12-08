# Ticket 09: shared-origin

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test shared_origin && cargo test`
Exit code 0. fmt and clippy silent. The `shared_origin_*` tests ran and passed: 7 in `calibration`, 3 in `ops`, 1 in `export`, 1 in `io`, 5 in `digiplot` state. Every `test result:` line reads `ok` (digiplot 157, digiplot-core 316, mcp 22 + 5, the LiterArthur import test ignored as before). Full output: `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket09-verify.txt`. A first run failed clippy (`bool_assert_comparison` in a new ops test); fixed and re-run clean.
Not done: the window was not launched, so the checkbox, the three-click run and the drag were exercised through the state and core tests, and the Slint file only compiled.

Correction pass 1: same command, exit code 0, fmt and clippy silent, every `test result:` line `ok` (digiplot 158, digiplot-core 317, mcp 22 + 5). Output: `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket09-verify-pass1.txt`. The window was still not launched.

## Review Notes

- Stored, off by default: `Calibration.shared_origin` (per Figure, in figure.json), `#[serde(default, skip_serializing_if = Not::not)]`, so an older file reads as off and a Figure with it off writes byte-identical JSON (the format 1 and 2 text tests still pass). Test: `shared_origin_is_off_by_default_and_when_absent`, `io::shared_origin_is_stored_per_figure_and_absent_means_off`.
- Checkbox "X1 = Y1 (shared origin)" in the Calibration panel (`app.slint`, `cal-shared-origin` callback, `App::set_shared_origin` in main.rs). It is one `edit`, so one undo step; on moves Y1 to X1's pixel (value kept), off keeps positions. Core: `Calibration::set_shared_origin`, tests `shared_origin_on_moves_y1_to_x1...`, `shared_origin_off_keeps_the_positions`, `ops::shared_origin_toggle_is_one_undo_step`. A toggle that would break the Calibration (Y1 landing on Y2's pixel row) is refused whole.
- Three clicks: `Calibrate.shared` + `run_slots(shared)` = X1/Y1, X2, Y2; `apply` expands the pending positions to X1, X2, Y1 (= X1), Y2. Test `shared_origin_run_is_three_clicks_then_apply` also checks the same mapping as a four-click run. The shared click snaps like X1 (x only). Prompt, status messages and the panel rows follow (Y1 row reads X1's pending position).
- One cross: `crosses()` draws one cross tagged `X1/Y1 = a / b`; `hit_cross` skips Y1 when shared, so a press selects/drags X1. `Calibration::set_point` with shared on moves the partner (X1 or Y1) to the same pixel and keeps its value, with both pairs checked and the whole change refused otherwise, so dragging, arrow nudges and agent edits all move both; values stay separate. Test `shared_origin_one_cross_and_a_drag_moves_x1_and_y1_together`.
- Mapping, Rotation correction, Exports unchanged: `shared_origin_gives_the_same_mapping_as_the_same_four_points` (also with Rotation correction), `export::shared_origin_export_is_unchanged_for_the_same_four_points` (byte-identical export). `axes()` and the exporter were not touched.
- Core Operation: `SetSharedOrigin { on }` (`set_shared_origin`), JSON shape in `json_shapes_are_stable`, `CalibrationState.shared_origin` exposed (serde default). `SetCalibration` keeps the Figure's Shared origin and then aligns Y1 to X1 (test `set_calibration_keeps_shared_origin_and_aligns_y1`).
- Choices to review: toggling Shared origin during a Calibration run drops that run's pending clicks (the click order changes); no MCP tool was added for the new Operation (left to ticket 11); `trace.rs` got `shared_origin: false` in a test struct literal only; `project.rs` needed no change because the flag lives in `Calibration`.


**Parent review round 1 (base aafb630a6c5cfd38fb5e86f6cfaf507232fb9e9d):** gps-reviewer (opus, high): 3 P3, all accepted; correction pass 1 sent.
- main.rs:2062 / state.rs:696: Y1 is hidden and cannot be hit when the flag is on and X1 is missing → skip Y1 only when X1 is set.
- ops.rs:480/523: SetCalibrationPoint and SetCalibration do not report a shared-partner move or Y1 alignment → add a note to the reply.
- state.rs apply: parent decision: the shared click snaps on both axes (x like X1, y like Y1).
- Accepted as is: toggling mid-run drops the pending clicks; the MCP tool is deferred to ticket 11.

**Correction pass 1 (implementer):**
- Finding 1: new `state::shared_cross(cal)` (Shared origin on and X1 set); `hit_cross` and `crosses()` skip Y1 only then, so Y1 alone (X1 missing) is drawn as `Y1 = v` and can be hit. Test `shared_origin_y1_alone_is_drawn_and_hit_while_x1_is_missing`.
- Finding 2: `SetCalibrationPoint` appends `; shared origin: <x1|y1> moved to the same pixel` only when the partner existed and actually moved; `SetCalibration` appends `; shared origin: y1 moved to x1's pixel` only when the alignment changed Y1's pixel. Other message text is unchanged (the mcp tests pass). Tests `set_calibration_point_says_when_the_shared_partner_moved` and the extended `set_calibration_keeps_shared_origin_and_aligns_y1` (including the no-note cases).
- Finding 3: new `state::snap_shared_calibration`: x snaps as X1 (to an X tick), y as Y1 (to a Y tick), Alt or no detected axes keep the click; `place_calibration` uses it for the shared click. This supersedes the "(x only)" remark in the Three clicks bullet above. Test `shared_origin_click_snaps_x_like_x1_and_y_like_y1` (replaces `shared_origin_click_snaps_like_x1`).


**Parent review round 2 (fresh gps-reviewer, same base):** no findings; all round-1 fixes confirmed. The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted. Known gap: the window has not been driven by hand (checkbox, 3-click run, drag).

## Blockers / Challenges

None beyond the clippy lint noted above. Remaining gap: no manual run of the window.

## Commits

- fa29433 feat: Shared origin, X1 and Y1 on one pixel with a 3-click Calibration run (ticket 09)

## Time Spent

13m (ticket-start.js to ticket-complete.js)
