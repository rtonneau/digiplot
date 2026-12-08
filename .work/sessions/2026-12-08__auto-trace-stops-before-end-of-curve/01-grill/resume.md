# Session: auto-trace stops before end of curve

**Date:** 2026-12-08T11:19:47.365Z
**Status:** Grill phase complete

## Problem Statement

A Line Auto-trace stops at the top of a steep stretch of the curve when markers of the same colour sit on the line. In the reported Project ("Screenshot 2026-12-08 085824", a depth-dose curve: MC simulation line plus Exp. data open circles, both the same blue), the trace ends at about 168.5 mm. The line goes on falling to about 177 mm, and none of that falloff gets a Point.

## Context & Constraints

- **Current behavior:** Reproduction: the Project's image, one include Trace zone along the curve, Dataset colour `#1e19fc`, ΔE 30, Line, N = 40. The 40 Points are spread evenly over 100 to 168.5 mm. Every marker on the falloff is one of the figure's own circles, not a Point. Diagnosis in `crates/digiplot-core/src/trace.rs`:
  1. `follow()` gives each piece the *nearest* run in the next column. At the peak (image column about 761) the line passes through an open circle. The circle's top arc is 1 px nearer than the line, so the main piece takes the arc. The arc ends a column later, and the line is then 5 px away, past `JUMP_BASE` (4 px). The main piece dies at grid column 664 (about 168.4 mm). Each circle further down breaks the falloff again: 21 pieces in all.
  2. `choose()` keeps the longest piece. It adds another only if that piece is at least `MIN_PIECE_SHARE` (20 %) of the longest's length **in columns** and shares no column with a kept piece. The falloff is about 500 px tall but about 80 columns wide, so its pieces are 5 to 29 columns long against the 127 needed. The one long piece (53 columns) overlaps the main piece. All are dropped ("21 pieces ignored").
  3. Separately, N points even in data x put only about 4 of 40 Points on a steep stretch, even when it is traced.
- **Pain point:** Colour cannot separate the line from same-colour markers, and neither can a Trace zone. A curve is cut at its most informative part (the falloff), and the user has to add those Points by hand.
- **Dependencies:** Keep the behaviour the existing trace tests cover: dashed lines bridged, a curve crossed by another, a legend sample of the same colour not taken as the curve, steep stretches read within a pixel or two, axes never traced, Trace zones, snap-x reads, skipped/bridged/ignored reporting. Keep LiterArthur-facing behaviour in `digiplot-core` (AGENTS.md). The Export format is unchanged.
- **Tech stack:** Rust 2024 workspace; `digiplot-core` (trace.rs), `digiplot` (Slint GUI, settings.json), `digiplot-mcp` (auto_trace tool).

## Success Metrics

- On a synthetic image of a curve whose steep falloff passes through open circles of the same colour (a regression test modelled on the report), a Line trace covers the curve to its end, and the circles' arcs are not read as the curve.
- All existing trace tests pass unchanged, unless a test asserts the old default sampling. Those switch to explicit even-in-data-x sampling, or to new expectations.
- With Line sampling "even along the curve", N Points are spaced at about equal on-screen length along the traced curve, so the falloff gets Points in proportion to its drawn length. With "even in data x", output matches today's sampling. Snap-x values still override both.
- The setting appears beside N in the trace row and in Settings, persists in settings.json, and the MCP `auto_trace` takes a `sampling` argument. The default is "even along the curve" in all three.

## Architecture & Approach

1. **Best-path curve search** replaces greedy `follow()` + `choose()` for Line traces:
   - **Nodes:** the column runs.
   - **Edges:** from a run to a run in a later column, within the existing jump limit (`JUMP_BASE` + `JUMP_PER_GAP` per skipped column) and bridge limit (dashed lines).
   - **Choice:** dynamic programming in column order picks the path that covers the most columns. On ties it picks the smoothest path (least total change of run centre), so the path stays on the line instead of going round a marker.
   - Same-colour markers on the line become dead-end side branches. A steep stretch stays part of the one path. A separate legend sample stays a shorter, disconnected path.
   - The "ignored" count still reports noticeable matching structures left out.
2. **Line sampling** (glossary term): `EvenAlongCurve` (default) or `EvenInX`, a new parameter of the core trace API.
   - `EvenAlongCurve` places N Points at equal arc length, in image pixels, along the traced samples. The first and last Points are the curve's ends. The arc length runs across bridged gaps but never across gaps too wide to bridge.
   - `EvenInX` is today's evenly spaced data x, log-even on a log x axis.
   - Snap-x values override both.
3. **Plumbing:** an app setting `trace_sampling` in settings.json beside `trace_kind`/`trace_n`, a dropdown beside N in the trace row and in Settings, and a `sampling` argument (`along_curve` | `even_x`) on the MCP `auto_trace` tool, with its docs (docs/mcp.md, tool descriptions).

## Assumptions & Trade-offs

- Same-colour markers sitting on the line cannot be told apart by colour or zone. The path search handles them structurally.
- The path score counts columns covered, not arc length. Arc length would favour detours round markers. Columns plus a smoothness tie-break keep the line.
- The new default changes the output of a Line trace without snap-x for existing users and MCP callers. This was accepted when the default was chosen.
- Line sampling is an app setting, not stored per Dataset or in project.json, so the Project format is unchanged.
- Not doing: row-wise tracing of near-vertical stretches, or reading curves that fold back in x (still one point per column).

## Open Questions

None.

## Notes

Diagnosed on the user's Project at `%LOCALAPPDATA%\digiplot\projects\Screenshot 2026-12-08 085824.digiplot` with a temporary test, since removed. The regression test should be synthetic (no dependency on that file).
