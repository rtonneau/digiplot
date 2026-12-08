# Implementation Plan

**Session:** auto-trace stops before end of curve
**Date:** 2026-12-08T11:34:34.026Z
**Estimated effort:** 1 day

## Strategy

First fix the cut curve in `digiplot-core`: a best-path search replaces greedy `follow()` + `choose()`, with a synthetic regression test of the reported case. Then add Line sampling to the core trace API and the `auto_trace` Operation, defaulting to even along the curve. Last, carry the setting to the GUI (trace row, Settings, settings.json) and the MCP tool, with docs.

## Tickets Overview

- **Ticket 1:** Line tracing picks the curve by a best-path search over column runs, so same-colour markers on the line and steep stretches no longer cut it.
- **Ticket 2:** Line sampling (even along the curve, the default, or even in data x) in the core trace API and the `auto_trace` Operation.
- **Ticket 3:** Line sampling in the GUI (dropdown beside N, Settings, settings.json) and the MCP `auto_trace` tool, with docs.

## Sequencing Rationale

Ticket 1 is the bug fix and stands alone. Ticket 2 needs a whole traced curve to space Points along it, so it comes after ticket 1. Ticket 3 only plumbs ticket 2's parameter into the two front ends.

## Risks & Mitigation

- **Risk:** the path search changes which structure is read as the curve in cases the old heuristics handled (legend sample, crossing curve, dashed line) → **Mitigation:** keep every existing trace test green. Keep the jump and bridge limits as the edge rule. Add the falloff-through-circles regression test.
- **Risk:** the DP is too slow on large images with many runs per column → **Mitigation:** edges only reach back within the bridge limit, and runs per column are few. Check that the test suite's run time does not grow noticeably.
- **Risk:** the new default changes Line trace output for existing tests and MCP callers → **Mitigation:** tests that assert even-in-x spacing select `EvenInX` explicitly. Note the default change in CHANGELOG and docs/mcp.md.

## Assumptions

- The Export format and project.json are unchanged. Line sampling is an app setting, sent per trace.
- Snap-x values still override the N-point sampling.
