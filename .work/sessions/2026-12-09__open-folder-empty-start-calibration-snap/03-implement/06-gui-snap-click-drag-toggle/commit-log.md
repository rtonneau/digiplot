# Ticket 06: gui-snap-click-drag-toggle

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` from the repository root (exit 0; full output in `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/ticket06-verify.txt`). fmt and clippy clean. Tests: digiplot 194 passed, digiplot-core 367, plus 28 + 6 in the other test targets, 0 failed. New in state.rs: `a_crossing_sets_both_coordinates_whatever_the_slot_reads`, `a_vertical_line_snaps_x_for_the_slots_that_read_x`, `a_horizontal_line_snaps_y_for_the_slots_that_read_y`, `nothing_near_leaves_the_click_as_it_is`, `snap_radius_is_in_screen_pixels` (zoom 1, 2, 0.5), `alt_snap_off_or_no_zoom_places_the_click_as_it_is`, `rotation_correction_and_the_shared_cross_read_both_coordinates`. In settings.rs: `snap` default `true` asserted in `defaults_match_todays_behaviour`, `snap: false` in `json_round_trip`, and an old file without the field loads `true` in `unknown_and_missing_fields_are_tolerated`. Gap: the Slint toolbar toggle and its tooltip compile but were not clicked in a running window; the place/move wiring in main.rs is exercised only through the state.rs functions.

## Review Notes

Base commit 398ebbf1ed274003868cc5e2ec00ff8569200716 (tree clean at start). Checked against the Acceptance Criteria:
- `Settings.snap: bool`, default `true`, `#[serde(default)]` so old files load `true`; `App::set_snap` saves through `save_settings` on every change. Tests above.
- View toolbar: a new `ToolbarToggle` ("Snap") after the Loupe controls, `on: root.snap`, calling `snap-set(!snap)`. The tooltip "Snap Calibration clicks to lines and crossings; hold Alt to place freely" is an overlay at the Window root, placed from the toggle's absolute position, so the tab strip does not cover it (std Button exposes no hover state).
- `place_calibration` (including the Shared-origin X1/Y1 click) goes through `App::snapped_calibration` -> `state::snap_calibration` -> core `snap_to_line`, radius `SNAP_RADIUS / zoom`. Alt (`App::alt`) or the setting off leaves the click as it is.
- Drag release (`Action::MoveCross` -> `move_cross`) snaps the same way, with `shared` taken from the Calibration's Shared origin.
- state.rs: `snap_calibration(image, reads, at, zoom, on, alt) -> CalibrationSnap { at, kind }` (kind is the effective `SnapKind`, for ticket 07's preview) and `calibration_reads(slot, shared, rotation) -> Reads { X, Y, Both }`. X1/X2 take x from a Vertical line or a Crossing (y too from a Crossing); Y1/Y2 take y from a Horizontal line or a Crossing; a line the slot does not read (a horizontal one for X1) gives `SnapKind::None` and the click unchanged. Rotation correction on, and the shared X1/Y1 cross, use both coordinates whatever the kind. The old `snap_calibration`/`snap_shared_calibration` tick versions and their tests were replaced.
- Removed `App::axes()` (no other user) and, with it, the `axes` cache of `Session`/`FigureState` in tabs.rs (it was written only by `App::axes()`); this touches tabs.rs, which is outside the ticket's file list, to avoid a dead cache with a stale doc comment. `detect_axes` stays in use by control.rs.
- Line endings kept: settings.rs stays CRLF in the working copy, the others LF (`git ls-files --eol` unchanged). No review rounds yet.

## Blockers / Challenges

None.

## Commits

- c449ae0 feat: Snap Calibration clicks and cross drags to lines and crossings, View toolbar toggle (ticket 06)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
