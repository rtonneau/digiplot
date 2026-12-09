# Ticket 05: core-line-snap

**Status:** ✅ Done

## Local Test Result

Base commit: 962a242520e28c98f9611903b51d10d80909014d (tree clean at start).

Verification Step: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core snap`
- `cargo fmt --check`: clean. `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo test -p digiplot-core snap`: 35 passed, 0 failed (the 26 new `snap::tests::*` plus existing tests whose names contain "snap").
- Full workspace `cargo test`: digiplot 191, digiplot-core 367, literarthur_import 1 (1 ignored, as before), digiplot-mcp 28, mcp_stdio 6: all passed, 0 failed.
- Evidence: `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/05-verify.txt`, `05-full-test.txt`.
- Timing (release, 2000x2000 image with a 50 px grid of grey lines, ad hoc test, not kept): 69 us per call at radius 8, 1.7 ms per call at the largest radius (50). Debug build: 2.9 ms and 65 ms.

Thresholds (documented in the module doc of `snap.rs`): ink = a channel over white differs from the window's per-channel median background by more than 30 of 255 (grey 200 on white passes, 235 does not); gaps bridged up to 4 px; a run must be at least 30 % ink; line piece = run of at least 20 px; tick = shorter run leaving a stem of at least 30 px by at least 3 px; band thickness at most 6 rows; window reach = 4 x radius clamped to 40..200 px, radius capped at 50 px; crossing slack 2 px.

API: `snap_to_line(&RgbaImage, x, y, radius) -> Snap { x, y, kind: SnapKind::{None, Vertical, Horizontal, Crossing} }`, `Snap::snapped()`; re-exported from lib.rs.

## Review Notes

Checked against the Acceptance Criteria, each with unit tests on synthetic images:
- New `digiplot-core/src/snap.rs`, exported from `lib.rs` (module and `Snap`, `SnapKind`, `snap_to_line`). The result carries the position and a kind (none / vertical / horizontal / crossing) for the UI marker; the coordinate not snapped stays exactly as given.
- 1-px black line on row 100 gives 100.5 (centre convention of axes.rs); 3-px and 2-px thick lines give the band centre; light grey 200 gridline, blue 2-px frame and a light line on a dark panel are found; 235 grey is documented as not seen.
- Crossing of a vertical and horizontal line (grey gridlines, an L-shaped corner of two axes, a tick leaving an axis) snaps both coordinates; two lines that do not run through each other snap to the nearer one only (design choice beyond the ticket: "crossing" requires the lines to meet within 2 px).
- Nearest of two parallel lines wins; an exact tie goes to the lower position (deterministic).
- Dashed (6 on, 3 off), dotted (1 on, 2 off) and the longest bridged gap (4) are found; gap 5 is not. A 5x5 blob, a bar just under 20 px, an "E" glyph and a short segment away from any stem are not lines. Sloped strokes (slope 1/4 up to 1/1, both directions, 1/3/5 px wide) are not lines; a stroke drifting 1 px per 40 px may count (test accepts either).
- Nothing near: position unchanged; radius boundary tested. NaN/infinite positions, far outside positions, zero/negative/NaN/infinite radius, 1x1 and empty images: no panic, unchanged or capped radius.
- Window: a line far away in a 2000x2000 image is ignored, a line beyond the capped radius too, junk outside the window does not change the result, and a line longer than the window is still judged by its part in it.
- Changes made while testing: MIN_RUN raised from 12 to 20 (and MIN_STEM to 30) after a 16-px "E" glyph stem snapped as a line; test fixtures corrected for radius/geometry mistakes of my own.
- Tick detection (a short run counts only when it leaves a long perpendicular line) is an addition so ticks of 3+ px snap while glyph strokes do not.
- Gap: no GUI wiring (tickets 06/07). `detect_axes` untouched.

## Blockers / Challenges

- Text versus short ticks: a tick is as short as a glyph stroke, so ticks are only accepted when attached to a long perpendicular line (axis). Known limit (module doc): a row of capitals can still show a horizontal run now and then, and dotted lines under 30 % ink or with gaps over 4 px are not bridged.
- Cost: the window is up to 401x401 px at the capped radius (65 ms in a debug build, 1.7 ms in release); at the radius the GUI will use at zoom 1 (8 px) it is about 70 us in release. If hover at very low zoom feels slow in debug builds, lower MAX_RADIUS/MAX_REACH.
- `cargo fmt` rewrites the new file to LF; line endings were converted back to CRLF afterwards (fmt --check passes).

## Commits

- c1c040f feat(core): line and crossing Snap detection (ticket 05)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
