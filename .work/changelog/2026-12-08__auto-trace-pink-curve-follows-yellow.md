---
bump: minor
floor: minor
---
- Line Auto-trace follows a curve's hidden stretches: where its colour is covered by another Dataset's curve drawn on top (a measured curve under a simulation on their common rise, for example), the trace runs along that curve and keeps to its own colour wherever it shows, so the curve is traced end to end. The trace message names the curves followed.
- New "Follow other curves where hidden" checkbox in the Trace control and in Settings (on by default, stored as `trace_follow_hidden`), and a `follow_hidden` argument of the MCP `auto_trace` tool; turn it off to trace the colour alone.
