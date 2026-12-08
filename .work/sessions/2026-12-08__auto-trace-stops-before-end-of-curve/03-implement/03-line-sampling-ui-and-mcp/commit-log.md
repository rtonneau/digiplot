# Ticket 03: line-sampling-ui-and-mcp

**Status:** ✅ Done

## Local Test Result

`cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check` (output in .scratch/tests/2026-12-08__auto-trace-stops-before-end-of-curve/03-test.txt, 03-clippy.txt): all test suites pass (109, 238, 1, 20, 5; 0 failed), clippy clean, fmt clean. New tests: settings without `trace_sampling` loads as along_curve and `even_x` round-trips (settings.rs), Line sampling index mapping (state.rs), MCP `auto_trace` `sampling` argument parsing, schema and description (tools.rs).

## Review Notes

Parent: base 045b857ea30a9fb114e4ad4a810fefd36f930c14; no pre-existing source changes. Mode: delegate. Recovery passes used: 0.

- AC1: Line sampling ComboBox ("Along curve" / "Even in x") under the kind/N/Trace row in app.slint (enabled with the Dataset, like N, also for Markers), and a Settings "Line sampling" button pair; `trace_sampling` in settings.json (serde default, missing field loads along_curve).
- AC2: the GUI trace passes the chosen sampling into the AutoTrace Operation (main.rs `trace`/`auto_trace`); the control/Live path carries it as an Operation field (core, ticket 02). Not run in a live window: GUI checked by compilation (slint) only.
- AC3: MCP `auto_trace` has optional `sampling` (`along_curve` | `even_x`), documented in the argument schema and the tool description.
- AC4: docs/mcp.md has a Line sampling section, a break-from-earlier-versions note and the tool table entry. CHANGELOG.md NOT edited, per the parent: the project uses changelog fragments written at session finish (.work/changelog/).
- Fixed after first compile: `shown_default_trace` tuple type extended for the sampling index.

Parent acceptance: inspected the slint diff (dropdown under the trace row, Settings button pair, trace callback carries sampling), settings default and MCP schema; the full workspace verification passed. The live window was not exercised (compile and tests only). CHANGELOG.md deliberately untouched: the fragment is written at /gps finish. No independent reviewer: plumbing of a reviewed core parameter, covered by tests. Accepted.

## Blockers / Challenges

None. Gap: the Slint layout of the new dropdown row was not looked at in a running window.

## Commits

- 578c215 feat: Line sampling choice in the GUI, settings.json and the MCP auto_trace tool (ticket 03, #3)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
