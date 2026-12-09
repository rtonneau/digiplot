# Ticket 01: core-point-snap

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot-core point_snap && cargo clippy --all-targets -- -D warnings && cargo fmt --check`

- point_snap tests: 16 passed, 0 failed.
- clippy: no warnings (finished clean); `cargo fmt --check`: clean.
- Extra: full `cargo test -p digiplot-core`: 528 unit tests passed, integration/doc tests passed.

## Review Notes

Base commit: f14dbc0ecb90df95bef2d62b2d7c7f7657f7170e. Review rounds: 0 (implementer self-check only).

Checked against the Acceptance Criteria:
- `snap_point(image, x, y, radius, colour, metric, tolerance) -> PointSnap { x, y, kind }` (kind `MarkerSymbol | Curve | None`) is in the new `point_snap.rs`, exported from `lib.rs` (with `PointSnapKind`, `MAX_SYMBOL_SIZE`). The window is radius + `MAX_SYMBOL_SIZE` (40 px), clamped to the image.
- Colour test is Auto-trace's: `trace::Matcher` made `pub(crate)` and a `matches_pixel` helper added (no duplication).
- Symbols: holes up to 40 px filled (open symbols), opening with a 5 px square removes thin strokes, 2-step regrow within the filled mask restores corners, blob centroid is the centre. Blobs over 40 px or cut by a window edge are rejected. Nearest candidate within the radius wins; a symbol beats a curve.
- Curve: nearest matching pixel in the radius, a disc follows the stroke to its centre, PCA direction, projection of the position on the centre line (flat and steep tested); speck (no direction) snaps to its centre.
- Unit tests (16) cover every case listed, including triangles within 0.5 px, tolerance 0 / NaN / 1e9, and an invariance test with ink far outside the window.
- Module doc describes method and known limits.

Changed after the first run: the steep-curve test's expected value was wrong (my arithmetic); the implementation was right. Clippy `type_complexity` and `int_plus_one` fixed.
Files: `crates/digiplot-core/src/point_snap.rs` (new), `lib.rs`, `trace.rs` (Matcher visibility + `matches_pixel`).
Remaining gaps: none known beyond the documented limits (strokes of 5 px or more count as a symbol body; symbols under 5 px are treated as a curve speck).

- Parent acceptance: re-ran the Verification Step (point_snap 16/16, clippy and fmt clean). Ticket review policy `risk`: no security, migration or breaking public API (additive core function), and the automated verification was seen passing, so no independent reviewer; diff inspected by the parent. Accepted: all Acceptance Criteria met. Model: opus (requested heavy).

## Blockers / Challenges

None

## Commits

- 88fe444 feat(core): snap a point to Marker symbol centres or the curve stroke centre (ticket 01)

## Time Spent

6m (ticket-start.js to ticket-complete.js)
