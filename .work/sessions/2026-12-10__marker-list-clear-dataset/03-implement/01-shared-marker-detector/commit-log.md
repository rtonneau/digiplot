# Ticket 01: shared-marker-detector

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt && cargo test -p digiplot-core && cargo clippy --all-targets -- -D warnings && cargo fmt --check` in `C:\DEV\RUST\digiplot`: exit 0. digiplot-core lib 562 passed (was 555; 7 new tests), clippy and fmt silent. A full `cargo test` over the workspace also passes (desktop crate 110, wasm 28, rest ok). Output: `.scratch/tests/2026-12-10__marker-list-clear-dataset/evidence/ticket01-verify.txt`.

The new thin-ring tests fail with the closing disabled (`CLOSE_HALF = 0`): `markers::a_thin_ring_is_found_at_delta_e_15_and_30`, the two `point_snap` ring tests and the `trace` ring test.

Manual check on the user's image (temporary example, since deleted): `snap_point` at radius 8, Markers only, MC colour (24, 23, 252): ΔE 10 `None` (the mask there holds only about 8 isolated pixels, no outline; not in the ticket), ΔE 15 `MarkerSymbol` at (484.43, 299.57), ΔE 20 (484.45, 299.55), ΔE 30 (484.5, 299.5); clicks inside, on the rim and 4.5 px right of the ring all snap to the same centre. Before the change ΔE 15 gave `None`.

## Review Notes

Parent: base bb2fbb1f33209afd91fa4834f454f1d17f5331f5; working tree clean before the ticket; recovery passes used: 0.

Criteria checked against the code and tests, no review rounds yet:
- Shared detector: new `crates/digiplot-core/src/markers.rs` (`find_symbols` on a mask, `find_markers` on an image region with colour, metric and tolerance). It holds the code moved out of `point_snap.rs` (hole fill, opening, regrow, blobs) plus the new gap closing. `MAX_SYMBOL_SIZE` is re-exported from `lib.rs` from its new place (`digiplot_core::MAX_SYMBOL_SIZE` unchanged), and `Marker` and `find_markers` are new exports.
- The gap closing is a dilation by a 3 by 3 square, hole fill of the dilated mask, then erosion by the same square with the outside counted as set (so symbols at the window or image edge keep their edge pixels). A plain closing followed by the hole fill was tried first and does not seal the user's ring: its ΔE 15 outline has a diagonal step with a one-pixel gap (a pair 2 px apart in x and y), which a 3 by 3 closing leaves open. Filling the dilated mask closes it. Gaps up to 2 px close, 3 px do not (test `an_outline_gap_of_two_pixels_closes_but_a_gap_of_three_does_not`).
- `snap_point` uses `find_symbols`; all 20 existing point_snap tests pass unchanged. It stays window-only.
- New tests: thin 2 px anti-aliased open ring of about 9 px (`markers::test_ring::thin_ring`, colour (24, 23, 252), two stretches about 60 % covered) snaps to its centre within 0.5 px at ΔE 15 and 30 from inside, on the rim and just outside, with Markers alone and with both; two such rings with 3 non-matching pixels between their outlines (premise asserted on the row) are two symbols, each click snapping to its own centre, and `find_markers` returns 2.
- Auto-trace `Markers` (`trace_markers`) now runs `find_symbols` on the grid's target mask (no side counted as cut) and keeps the median-size spread filter on the symbol body area. Every existing trace test passes unchanged (no assertion changed). Behaviour changes to mention in the commit message: open symbols are now one symbol each (before, an open ring was a blob of its outline pixels, or several fragments at a tight tolerance); a connecting line or error bars of the colour are no longer part of a blob; a speck or symbol below the 5 px opening is no longer found (the old minimum was 3 pixels); a blob over 40 px is no longer counted in `ignored` (it is not a symbol), only symbols off the median size are. `MIN_BLOB_PIXELS` is removed. New trace test: three thin rings plus a connecting stroke at ΔE 15 give three points at the ring centres.
- Docs: `markers.rs`, `point_snap.rs` and `trace.rs` module docs describe the gap closing and the shared detector.
- Files were LF after my edits; I converted `lib.rs`, `point_snap.rs`, `trace.rs` and `markers.rs` back to CRLF like the rest of the working tree.

Parent acceptance: re-ran `cargo test -p digiplot-core` (562 passed), clippy -D warnings and fmt --check: clean. Diff inspected against every Acceptance Criterion (shared `markers.rs`, gap closing, snap and Auto-trace Markers on it, thin-ring and 3 px-gap tests, module docs). Ticket review policy `risk`: no security/migration/public-API change and verification seen passing, so no independent reviewer. Accepted.

## Blockers / Challenges

The plain closing (dilate then erode, then hole fill) did not close the user's ring at ΔE 15 because of a diagonal one-pixel gap; changed to fill the holes between the dilation and the erosion (see Review Notes). The first synthetic ring was too small and too gappy (its ΔE 15 body was under the 5 px opening); radius and the width of the weak stretches were tuned to match the user's profile (body about 56..61 px). ΔE 10 on the user's image still finds nothing: out of scope. Remaining gap: the Slint and web front ends were not touched or run; only the core crate changed.

## Commits

- 25685b5 fix: shared marker detector closes thin ring outline gaps (ticket 01)

## Time Spent

17m (ticket-start.js to ticket-complete.js)
