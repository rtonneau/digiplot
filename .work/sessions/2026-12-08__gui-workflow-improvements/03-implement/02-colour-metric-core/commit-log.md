# Ticket 02: colour-metric-core

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (exit 0).
Output kept in `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/02-verification.txt`.

- digiplot (GUI) 75 passed; digiplot-core 202 passed (new: Lab conversion known values, lighter cyan
  shade traced under delta E while RGB 60 misses it, other hues not matched under delta E 10 or 40,
  bad-tolerance and nothing-matched messages name the metric and its default, Dataset trace
  settings resolution and serde round trip, `set_trace_settings` one undo step and metric-switch
  tolerance reset, `auto_trace` metric/tolerance precedence); `literarthur_import` 1 passed, 1 ignored
  (needs the literarthur binary, as before); digiplot-mcp 17 unit + 4 stdio passed (tool list now
  has `set_trace_settings`; the stdio test stores settings, traces with `metric`, checks project.json).
- fmt and clippy clean.

## Review Notes

Base commit: 0dafbc24237c713151a1899b76eb1df2a3f5376e. Review rounds: 0 (first implementation pass).

- AC1: `Dataset.metric: Option<ColourMetric>` and `tolerance: Option<f64>` (serde default, skipped when
  unset, so old Projects read and write unchanged); missing means delta E 10; RGB default 60
  (`DEFAULT_RGB_TOLERANCE`, `DEFAULT_DELTA_E_TOLERANCE`; the old `DEFAULT_TOLERANCE` is gone, nothing used it).
- AC2: `trace.rs` `Grid::new` compares in CIELAB (CIE76, sRGB D65, small in-core conversion with a LUT, no
  new dependency) when the metric is delta E. Fixture: target (0,200,200), stroke (90,215,215): delta E 8.6,
  RGB distance 92. Delta E traces it, RGB 60 reports NothingMatched; a red wave is not matched by cyan, green
  or blue targets even at delta E 40. The existing trace tests pass under the new default (delta E 10) with
  no tolerance change; tests that passed explicit tolerances (80, 8, 120) now pass them as `ColourMetric::Rgb`.
- AC3: `Operation::AutoTrace` and the MCP `auto_trace` take optional `metric`. Effective metric/tolerance:
  explicit, else Dataset, else delta E default (`Dataset::trace_settings`); an explicit metric that differs
  from the Dataset's gets its own default tolerance when none is passed. The outcome message states the
  metric and tolerance used.
- AC4: `TraceError::BadTolerance { metric, tolerance }` and `NothingMatched { metric, .. }` messages name the
  metric and its default; no hardcoded "RGB distance ... 60" for delta E (tested both ways).
- AC5: `Operation::SetTraceSettings { dataset, metric, tolerance }` (JSON op `set_trace_settings`) plus
  `Project::set_trace_settings`; changing the metric resets the tolerance to its default, the same metric keeps
  it; neither given is refused (`OpError::NoTraceSettings`). Also added an MCP tool `set_trace_settings` so
  agents can store them (the ticket text only names the Operation; the tool is thin and tested).
- AC6: `docs/mcp.md` has a Colour metric section (metrics, delta E scale, precedence, the break) and the tools
  table; Export untouched (export.rs not changed; `literarthur_import` fixture test unchanged and passing).
- Beyond the file list: `crates/digiplot-core/src/lib.rs` (re-exports), and `metric: None` added to
  `AutoTrace` literals in `crates/digiplot-core/src/control.rs`, `crates/digiplot/src/control.rs` and
  `crates/digiplot/src/main.rs` so the GUI keeps compiling (no GUI behaviour change besides taking each
  Dataset's stored settings and the delta E default). `ProjectState` was not extended with the settings (not in
  the ticket); ticket 03 may want it.

## Blockers / Challenges

None. Note: delta E 10 is tighter than RGB 60 for most hues (it only reaches further for greens and cyans),
so the old tolerance of 60 now means a much looser match under delta E; default left at 10 as ADR 0007 states,
and every existing fixture traced fine with it.

## Commits

- 817bca4 feat: per-Dataset colour metric, CIELAB delta E default (ticket 02)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
