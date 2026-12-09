# Session: auto-trace pink curve follows yellow

**Date:** 2026-12-08T22:33:34.722Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

A Line Auto-trace of a curve that lies partly under another curve misses the hidden stretches. On the reported MATLAB figure (Draft `pasted-20261208-213220`), the Measured (pink) curve is traced only from data x ≈ 5.7 to ≈ 12.4. Its rise and the end of its tail are covered by the Simulation (yellow) stroke and get no Points. Pink should be followed where it shows, and the yellow curve where pink is hidden, out to where the curves end together.

## Context & Constraints

- **Current behavior:** Reproduced on the Draft's image (498×396 px) with each Dataset's own colour and tolerance (Measured `#ea24e7` ΔE 21, Sim `#e7af2b` ΔE 20). Pink matches only over image x ≈ 218–459 px. On the rise (x 104–217 px) pink lies under the yellow stroke. Only stray fringe pixels show (x≈110, 158–170), so the best pink-only path starts after the peak. Over the tail (x 460–480 px) pink converges into the yellow stroke and disappears, while yellow goes on to x≈480. The crossing at x 332–350 is already bridged. The previous session (#9) named this as a separate follow-up.
- **Pain point:** Colour alone cannot see a curve under another one. Whole stretches of the curve are lost, and the user has to add them by hand.
- **Dependencies:** Keep every behaviour the existing trace tests cover: best path, dashed lines bridged, crossings, same-colour markers on the line, legend samples left out, Trace zones, snap-x, Line sampling, axes never traced. Keep LiterArthur-facing behaviour in `digiplot-core`. The export format and project.json do not change.
- **Tech stack:** Rust 2024 workspace. `digiplot-core` (`trace.rs`, `ops.rs` `Operation::AutoTrace`), `digiplot` (Slint GUI, `settings.rs` settings.json), `digiplot-mcp` (`auto_trace` tool, docs/mcp.md).

## Success Metrics

- On a synthetic regression image, a Line trace with follow-hidden covers the whole pink curve, end to end. In the image, the pink curve's rise and tail are covered by a yellow stroke drawn on top, and the yellow curve is a second Dataset. Where pink and yellow separate, the Points lie on pink, not yellow.
- With follow-hidden off, the output is identical to today's. All existing trace tests pass unchanged.
- The trace report names the Dataset followed and the number of columns read along it.
- The switch is a checkbox "Follow other curves where hidden" in the trace row and in Settings, persisted in settings.json. It is also an optional `follow_hidden` argument of `Operation::AutoTrace` and of the MCP `auto_trace` tool, documented in docs/mcp.md. It defaults to on everywhere.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.

## Architecture & Approach

1. **Hidden stretch** (glossary): a stretch of a Dataset's curve covered by another Dataset's curve drawn on top of it.
2. **Core (`trace.rs`):** the trace API takes the other Datasets of the Figure as covering curves. Each one is a colour with its own metric and tolerance. The Grid marks each pixel as target, covering (matches a covering colour and not the target) or none. The target's Trace zones and search area apply to both. In the best-path search:
   - A run is a target run if it has target pixels, else a covering run.
   - A target column scores more than a covering column, so the path stays on the target colour wherever it continues. It runs along a covering curve only where the target is hidden, including to that curve's ends.
   - Ties still go to the smoother path.
   - A path with no target run is never the curve.
   - `TraceResult` records the columns read along each covering Dataset, and `describe()` reports them ("hidden under Sim over N columns").
3. **Switch `follow_hidden`** (default true): with it off, no covering colours are passed, and the trace is today's. Markers traces ignore it.
4. **Plumbing:** `Operation::AutoTrace` gets `follow_hidden: Option<bool>`. It collects the other Datasets' colours and `trace_settings()`. The app setting `trace_follow_hidden` goes in settings.json next to `trace_sampling`, with a checkbox in the trace row and in Settings. The MCP `auto_trace` tool gets a `follow_hidden` argument, documented in docs/mcp.md and the tool description.

## Assumptions & Trade-offs

- Assumes that where a curve is hidden, it runs under another Dataset's curve, and that every curve drawn on top has its own Dataset.
- A curve that really ends beside a longer Dataset curve is extended along it. Untick the switch for such a figure.
- Not doing: per-Dataset "hidden under" lists (project-format change), using the image palette colours, or following hidden stretches for Markers traces.

## Open Questions

None.

## Notes

The pink fringe on the rise lies a few pixels off the yellow centre. The path may step onto it briefly, which is the true pink position there.
