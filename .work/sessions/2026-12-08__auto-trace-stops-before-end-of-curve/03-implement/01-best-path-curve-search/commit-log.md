# Ticket 01: best-path-curve-search

**Status:** ✅ Done

## Local Test Result

Verification Step: `cargo test -p digiplot-core trace && cargo clippy --all-targets -- -D warnings && cargo fmt --check` (CARGO_TARGET_DIR in the scratch dir). Result: 49 trace tests passed (0 failed), clippy clean, fmt clean (`VERIFY_OK`). Also `cargo test` for the whole workspace: all suites passed (109 + 233 + 1 + 19 + 5, 1 pre-existing ignored).

Red/green: the new test `a_falloff_through_same_colour_circles_is_traced_to_its_end` fails on the old code (last Point at px 405.5, the peak, instead of 470) and passes on the new. Evidence in `.scratch/tests/2026-12-08__auto-trace-stops-before-end-of-curve/evidence/` (`new-test-fails-on-old-code.txt`, `verification.txt`, `full-test.txt`).

Real Project check (`Screenshot 2026-12-08 085824.digiplot`, Dataset 0, ΔE 30, include brush zone, Line N=40, read-only via a temporary integration test, since deleted): the 40 Points now run from x = 100.20 to 176.60 (image px 97.5 to 841.5), against px 761.5 / 168.4 mm before. The falloff is covered (170.72 -> 83.5 %, 172.68 -> 43.4 %, 174.64 -> 10.5 %, last Point at 176.60, y 0.35) and the peak region (px 746, y 102.4) matches the figure. Output in `evidence/real-project-after.txt`. It reports "ignored 17 other pieces of this colour" (the circles). N points are still even in data x here, so only about 4 Points sit on the falloff; that is the sampling ticket.

## Review Notes

Parent: base 333643166d01e6e7ce4027b379b76c1c8ac0d544; no pre-existing source changes (only gps session files under .work/). Mode: delegate. Recovery passes used: 0.

Implementer, against the Acceptance Criteria (parent review rounds not yet run):

1. `follow()`, `choose()` and `Piece` are removed from `trace.rs`; `find_curve` + `best_path` (dynamic programming over column runs, edges within `JUMP_BASE` + `JUMP_PER_GAP` per skipped column and `bridge_limit`, score = columns covered, tie = least total change of run centre, nearest column kept on a full tie) replace them. Candidate previous runs are found with a binary search on the sorted runs of each column, so a busy column does not make it quadratic.
2. New synthetic test: plateau, 7 px/column falloff, ten open circles of the same colour (radius 4, about 2 px outline) on the plateau, at the peak, just above/below the line and down the falloff. It asserts 40 Points, the last at the curve's end (px 470, y 480), every Point within 2.5 px of the true line, circles reported as ignored, and Points on the falloff.
3. `ignored`: runs not on a kept path are grouped into structures (neighbouring columns, within `RUN_GAP` px); structures of at least `NOTICEABLE_COLUMNS` runs count. The legend sample test still gives exactly 1. Additional paths beside the first (the old hole logic: at least `MIN_PIECE_COLUMNS`, 20 % of the first, columns not spanned by a kept path, searched per free interval) are kept, so the "hole" test passes unchanged.
4. All pre-existing trace tests pass unchanged. Module docs rewritten for the new method.

Decision to flag: the circles are now reported through `ignored` (14 in the synthetic test, 17 on the real Project) where the old code reported 21 broken pieces; the wording "other pieces of this colour" is unchanged.

Parent acceptance: inspected the diff (trace.rs only) against all four criteria; DP edges and score match the spec, search bounded by bridge_limit with a binary search per previous column. Red/green evidence and the real Project check (now reaches 176.6 mm) are credible. No independent reviewer: single-file, localized change with strong test evidence. Accepted.

## Blockers / Challenges

First draft of the new test drew the circle outline with a 0.6 px half width; anti-aliasing made the outline too faint to match at ΔE 10, so the circles were invisible to the tracer and the test was vacuous (ignored = 0). Widened to 0.9 and added the `ignored > 0` assertion; the red/green run above uses that version. No other blockers.

## Commits

- 3da5efa fix: trace a Line by best-path search so same-colour markers and steep stretches no longer cut it (ticket 01, #3)

## Time Spent

9m (ticket-start.js to ticket-complete.js)
