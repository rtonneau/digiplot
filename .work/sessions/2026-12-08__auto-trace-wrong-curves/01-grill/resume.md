# Session: auto-trace-wrong-curves

**Date:** 2026-12-08T22:21:57.215Z
**Status:** Grill phase complete
**Size:** Small

## Problem Statement

Auto-trace (line) of every curve of a figure is cut short. On a MATLAB figure with a light-grey frame and a dark-green curve, the green curve (Linac beam) is traced only from its falling edge to part of its baseline; its rise and plateau are missing. The pink (Measured) and yellow (Simulation) curves are traced only right of their peak.

## Context & Constraints

- **Current behavior:** `search_bounds` cuts the search area to the frame found by `detect_axes`. The frame here is light grey (luminance 165 to 207, above `DARK_LUMINANCE` = 160), so it is not found; instead the dark-green curve passes as dark, and its baseline (y 293, x 227 to 459) becomes the x axis and its vertical rise (x 102.5, y 106 to 274) the y axis. Every trace is then searched in x 105 to 459, y 106 to 291 only, which cuts off the peaks (y about 44) and the green rise (x about 102). Reproduced headlessly on the Draft `pasted-20261208-213220` with each Dataset's own colour, tolerance and zones.
- **Pain point:** a dark coloured curve is taken for an axis, and the trace silently loses whole stretches of every curve.
- **Dependencies:** `detect_axes` also serves the Calibration tick snapping; its public API stays the same.
- **Tech stack:** Rust, `digiplot-core` (`axes.rs`, `trace.rs`), `image`.

## Success Metrics

- A dark coloured stroke (for example dark green or navy) is never reported as an axis or frame line by `detect_axes`; a regression test covers it.
- On the reported figure, the Linac trace spans the whole curve (rise, plateau, drop, baseline) and the Simulation trace (without its stray zone) spans x from about 0.8 to the right edge.
- Existing axis-detection tests (black and grey axes, gridlines, crossing curves, ticks) still pass; `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.

## Architecture & Approach

In `axes.rs`, a pixel counts as an axis pixel only when it is dark and near-neutral: the spread between its channels (over white) is at most `MAX_NEUTRAL_SPREAD` (60). Axes and frames are black or grey; a dark coloured stroke is a curve. With no axis found, the trace searches the Crop region or whole image, as already documented.

## Assumptions & Trade-offs

- Assumes axis lines are achromatic. A coloured axis spine (for example a twin-axis plot with a coloured y axis) is no longer detected, so neither snapped to nor kept out of the trace.
- Not done here: the light-grey frame itself is still not detected (raising `DARK_LUMINANCE` would also catch gridlines).
- Not done here: where two curves overlap (the pink rise lies under the yellow stroke, visible only as a blended fringe) a tolerance wide enough for the fringe also matches the other colour. That needs a separate change (for example excluding other Datasets' colours).

## Open Questions

N/A

## Notes

The Draft's settings also hurt the result: Measured uses ΔE tolerance 100 (matches almost any colour), and the Simulation Dataset's include zone lies over the legend, so with its zone it finds nothing.
