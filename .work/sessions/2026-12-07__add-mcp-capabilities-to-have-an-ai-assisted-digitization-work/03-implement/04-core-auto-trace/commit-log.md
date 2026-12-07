# Ticket 04: core-auto-trace

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot-core trace`: 27 passed, 0 failed (22 in `trace::tests`, 5 `ops::tests::auto_trace_*`; the name filter also matches the ops tests). Output in `.scratch/tests/2026-12-07__add-mcp-capabilities-to-have-an-ai-assisted-digitization-work/evidence/04-trace-tests.txt`.

Also: `cargo fmt --check` clean (`04-fmt.txt`), `cargo clippy --all-targets -- -D warnings` clean (`04-clippy.txt`), full `cargo test` green: 63 + 180 + 1 passed, 1 ignored as before, 0 failed (`04-full-tests.txt`).

## Review Notes

Base: cec9d3d82abbb237172a8006cd0115bc08a383e9. Pre-existing changes: none (clean tree). Mode: delegate (implementer opus, effort high).

Changed files: new `crates/digiplot-core/src/trace.rs`; `ops.rs` (new `Operation::AutoTrace { dataset, kind, n, tolerance, replace }`, `apply_with_image(history, op, Option<&RgbaImage>)`, `apply` is now `apply_with_image(.., None)`, new `OpError::{NoImage, DatasetNotEmpty, Trace}`); `lib.rs` (module and re-exports: `apply_with_image`, `auto_trace`, `TraceKind`, `TraceResult`, `TraceError`, `DEFAULT_TOLERANCE`, `DEFAULT_POINTS`, `MAX_POINTS`).

Acceptance Criteria:
- Line trace: search area is the Crop region cut to the `detect_axes` frame, clear of axis lines (half thickness + 1.5 px); per column runs, pieces followed through gaps (dash gaps up to max(15 px, 4 % of width)); sampled at `Project.metadata.snap_x` (sorted, ascending output) else N points (default 20, parent-corrected from 50) even in data x over the curve extent, log-even on a log x axis; needs a complete Calibration (`TraceError::Calibration`). Curve is read by joining samples in data x, so rotation correction and a reversed x axis work (no `to_pixel` needed). Tests: linear and log snap-x, N linear and N log-even, reversed axis, rotation-correction equivalence, dashed line, hole in the curve (snap-x skipped and listed in the message), crossing curve, legend swatch of the same colour ignored, steep stretch, crop limits, tight tolerance on an anti-aliased line, transparent background, snap-x <= 0 on log axis.
- Markers: 8-connected blobs, size filter (>= 3 px and within 1/3 to 3 times the median blob), centroid of pixel centres, ordered by pixel x; needs no Calibration. Tests: five markers with a different-colour marker and a speck ignored; swatch too large ignored.
- Operation: replaces the Dataset's Points in one undo step (undo/redo checked), refuses a non-empty Dataset without `replace`, refuses when nothing matched, refuses without image (`apply` and `apply_with_image(None)`), refuses a missing Dataset, bad tolerance, incomplete calibration; History unchanged on every refusal. JSON shape round trips and readable error for an unknown `kind`.
- Black axes not traced: test with box frame, black diagonal curve, target black and near-black.

Design notes for tickets 05-07: `Operation::AutoTrace` uses the Dataset colour (`Project::colour_of`); `n` and `tolerance` are optional (defaults 20 and 60; parent corrected N from 50), `replace` defaults to false in JSON. `OpOutcome.message` carries `TraceResult::describe()` (skipped snap-x values, count read across gaps, ignored pieces, searched area); `new_points` lists all the new indices. Callers pass the Project's loaded image to `apply_with_image`.

Known limits (documented in the module doc): the longest piece of the colour is the curve, so a legend sample or label of the same colour outside the curve's column range and longer than 20 % of it would join it (Crop region fixes it); vertical stretches give one point per column; touching markers merge into one blob. A black curve that itself looks like an axis line to `detect_axes` shrinks the search area; then a Crop region on the interior is the fix (the error says so when no room is left).

After review: first run of the ops test failed on my own expected value (line drawn on pixel indices, 1 px offset in pixel-centre coordinates); the test expectation was corrected, trace code unchanged.

Parent corrections before review: `DEFAULT_POINTS` 50 -> 20 (approved design: default 20) and the matching ops.rs doc comment.
Independent review (opus, fresh context, base cec9d3d, stable diff incl. the parent's DEFAULT_POINTS edit): all criteria met, deterministic; 0 P0-P2, 2 P3.
- P3 trace.rs `trace_line`: a line found but no snap-x value on it was reported as NothingMatched ("check the colour/tolerance"): fixed by the parent with `TraceError::NoSnapXReached { skipped, curve_x }` (message names the snap-x values and the curve's x range) and test `snap_x_values_all_off_the_curve_are_named_not_a_colour_problem`.
- P3 commit log said default N=50: corrected.
- Gap: evidence predated the parent's edit: parent re-ran fmt, clippy -D warnings (clean) and cargo test (63 + 181 + 1, 0 failed; evidence/04-parent-full-tests.txt).
Acceptance: criteria met, verification re-run, no unresolved actionable findings.

## Blockers / Challenges

None

## Commits

- cd8f653 feat(core): Auto-trace of lines and markers as an Operation (ticket 04)

## Time Spent

12m (ticket-start.js to ticket-complete.js)
