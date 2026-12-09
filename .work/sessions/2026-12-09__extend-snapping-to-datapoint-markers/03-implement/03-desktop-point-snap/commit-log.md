# Ticket 03: desktop-point-snap

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` from the repo root: exit 0, no warnings; all test suites ok (digiplot bin 109 passed incl. the 2 new, digiplot-core 538 passed, others ok). Full output: `.scratch/tests/2026-12-09__extend-snapping-to-datapoint-markers/evidence/verify.txt`.

## Review Notes

Base commit: 2b37acfcd0cb51b9d6e4e342593d965e7873ff8a. Review rounds: 0.

- Click / drag: `drag_end` resolves the released action through `App::snapped_point_action` (core `snap_point_action`, Snap setting, `self.alt`), so Alt and Snap off place freely. The dragged Point is drawn at `moving_point_snapped`'s position (`markers()` now takes the shown position).
- Hover: `App::point_snap_now` (core `point_snap_preview` for hover, `moving_point_snapped` while dragging) feeds the existing snap marker; new Slint int property `snap-point-kind` (0 Calibration, 1 symbol: square frame + cross, 2 curve: smaller plain cross) on the canvas, the Loupe and `SnapMark`; `snap-crossing` untouched, so the Calibration preview is unchanged.
- Tests (main.rs): `a_pick_click_snaps_to_the_marker_symbol_unless_snap_is_off_or_alt_is_held`, `a_pick_hover_previews_the_snap_and_the_drag_shows_it` (synthetic 40x40 image: red disk and red 2 px line; symbol vs curve kind, Alt, Snap off, off-symbol, non-Pick mode).
- Hint: `mode_hint` Pick uses core `PICK_HINT`; Snap toggle tooltip and README "Using the app" (Pick) mention Points.
- Manual check: NOT done in the GUI (no GUI automation); verified by the unit tests above on the synthetic image only. The Slint rendering of the new marker kinds was compiled but not looked at.
- The Snap toggle tooltip is now one long line; not seen on screen.

- Parent acceptance: re-ran fmt, clippy -D warnings and the full cargo test (all pass). Ticket review policy `risk`: UI wiring over the ticket-02 API, no security/migration/persisted state, automated verification seen passing, so no independent reviewer; diff inspected by the parent (release uses `alt`, preview uses `hover_alt`, matching the Calibration path). Gap kept open: the preview marker shapes and tooltip were not looked at in a running window. Accepted. Model: sonnet (requested medium).

## Blockers / Challenges

None. (A first test image used a radius-3 disk, below the 5 px symbol minimum, so it snapped as a curve; the fixture was enlarged.)

## Commits

- 54666ae feat(desktop): Pick clicks, Point drags and hover snap to Marker symbols and curves (ticket 03)

## Time Spent

7m (ticket-start.js to ticket-complete.js)
