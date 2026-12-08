# Ticket 02: line-sampling-core

**Status:** ✅ Done

## Local Test Result

`cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`: all tests pass (core 238, plus digiplot 109, mcp 19 + 5, importer 1), clippy and fmt report nothing.

## Review Notes

Parent: base 828961e18a3d9933899a342d03a714ff605a26c6; no pre-existing source changes. Mode: delegate. Recovery passes used: 0.

- `LineSampling` (`EvenAlongCurve` default, serde `along_curve`; `EvenInX`, serde `even_x`) added in trace.rs, exported from lib.rs; `auto_trace`/`auto_trace_with_zones` take `(n, sampling)`; `Operation::AutoTrace` has optional `sampling` (serde default). The `auto_trace` Operation is the path used by the GUI, MCP and control; those only pass the default.
- `even_along_curve` walks cumulative pixel arc length over the traced samples, skips segments whose missing columns exceed the bridge limit, places N targets at equal arc length (ends = curve ends); `bridged` counts Points in noticeable gaps; `skipped` stays empty. `TraceResult` gained `sampling`; `describe()` says "evenly spaced along the curve" or "in data x"; `x_range` kept.
- Tests added: steep-stretch on-screen spacing vs even-x, wide gap never crossed, dashed line bridged, snap-x overrides, Operation parses with/without `sampling`. Existing even-x tests now pass `EvenInX`; the json_shapes test cases carry `sampling`.
- Optional manual check on the user's Project not run.

Parent acceptance: read `even_along_curve` (arc length skips gaps over the bridge limit, ends included) and the Operation field. Ran the optional real-Project check myself with a temporary integration test, since deleted. N=40: EvenAlongCurve puts 16 Points past 168.5 mm (169.0 to 176.6 mm, about 0.4 mm apart down the falloff); EvenInX puts 5, as before. settings.rs, tabs.rs and view.rs showed only line-ending noise (no content diff) and are left out of the commit. No independent reviewer: changes the Operation JSON with an optional field defaulting to the agreed value, covered by parse tests. Accepted.

## Blockers / Challenges

None

## Commits

- ba27f4a feat: Line sampling even along the curve (default) or even in data x, in the core trace API and auto_trace Operation (ticket 02, #3)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
