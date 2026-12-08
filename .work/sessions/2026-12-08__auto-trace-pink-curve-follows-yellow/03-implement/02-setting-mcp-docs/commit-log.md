# Ticket 02: setting-mcp-docs

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: exit 0. No fmt diff, no clippy warnings. Tests: digiplot 180, digiplot-core 335 (+1 doc), digiplot-mcp 28 unit + 6 stdio, all passed. Output: `.scratch/tests/2026-12-08__auto-trace-pink-curve-follows-yellow/02-verify.txt`.

## Review Notes

Base: dda9fd2ac406b29563111a270fb6d429ade98c3c. Inline ticket, so it was self-reviewed against the diff.
- settings.json: `trace_follow_hidden` defaults to true (struct-level `serde(default)`, so an older file reads as true). The settings tests cover the default, a save/load round trip with false, and an old file.
- GUI: a "Follow other curves where hidden" CheckBox under the Line sampling list in the trace row (`trace-follow-hidden`, set from the setting via `apply_trace_defaults`), and one in Settings under Line sampling (`settings-set-trace-follow-hidden` → `set_default_trace_follow_hidden`, saved, shown through `shown_default_trace`). The `trace` callback carries the flag to `auto_trace`, which passes `follow_hidden: Some(..)`.
- MCP: `AutoTraceArgs.follow_hidden: Option<bool>` is passed straight to the Operation (None means true). The tool description mentions it, and a new test checks parsing, the schema and the description. docs/mcp.md: the tool table and a new "Hidden stretches" section.
- Agent paths through the GUI control port and headless keep `None` (the default, true), as documented.

## Blockers / Challenges

The first edit of the tool description put literal `
` text in place of line continuations, which the stdio test that requires single-spaced descriptions caught. Fixed.

## Commits

- eebd27b feat: 'Follow other curves where hidden' setting, MCP follow_hidden and docs (ticket 02)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
