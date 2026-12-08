# Ticket 01: core-follow-hidden

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core`: exit 0, no fmt diff, no clippy warnings, 335 lib tests passed (+1 doc test), including `a_line_follows_its_hidden_stretches_along_a_covering_curve`, `without_covering_curves_a_line_is_traced_in_its_colour_alone`, `a_covering_curve_alone_is_never_the_line` and `auto_trace_follows_hidden_stretches_along_other_datasets_unless_told_not_to`. Output: `.scratch/tests/2026-12-08__auto-trace-pink-curve-follows-yellow/01-verify.txt`.

A temporary test (since removed) traced the real Draft `pasted-20261208-213220`. Measured without follow: image x 218 to 458 px. With follow: 80 to 480 px, "followed where this colour is hidden under Linac over 25 columns, Sim over 132 columns".

## Review Notes

Base: 21d0f65b436146af325e304b5ab9cfe9f282a03d (no pre-existing changes besides the gps session record). Inline ticket, so it was self-reviewed against the diff (Ticket review: risk; the new public API `auto_trace_covered`/`CoveringCurve` and the `follow_hidden` field have direct tests, and the Verification Step was seen passing).
- API: `auto_trace_covered(..., covering: &[CoveringCurve])`. `auto_trace_with_zones` delegates with `&[]`, and a test asserts that result equals the no-covering result.
- Grid: the per-pixel class is none, target, or covering k. A covering colour is checked only where the target does not match, inside the same bounds and the same Trace zone mask. Covering runs within RUN_GAP of a target run are dropped, so the spans of a column stay disjoint and sorted.
- Path search: a target run scores 2 and a covering run 1. The top path must have a target run. find_curve lengths (longest, MIN_PIECE share) count target columns only. With no covering curves the score is 2×columns, so the choice is unchanged.
- left_out ignores covering runs. `TraceResult.hidden` and `describe()` report "hidden under <name> over N columns".
- `Operation::AutoTrace.follow_hidden: Option<bool>` (serde default, skipped when None). None or true passes every other Dataset (`colour_of`, `trace_settings(None, None)`), false passes none. GUI, control and MCP callers pass `None` for now; ticket 2 wires the setting.
- At most 253 covering curves (u8 class); invalid tolerances are skipped. Markers ignore covering.

## Blockers / Challenges

The first version of the regression test expected yellow wherever the offset was below 8 px. The pink fringe shows above yellow in the transition, and the path correctly takes it, so the test now accepts either curve there and requires pink only where the curves are 8 px or more apart.

## Commits

- fefcccf fix: Line Auto-trace follows hidden stretches along other Datasets' curves (ticket 01)

## Time Spent

6m (ticket-start.js to ticket-complete.js)
