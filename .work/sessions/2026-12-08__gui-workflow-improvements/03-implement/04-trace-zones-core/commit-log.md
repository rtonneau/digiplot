# Ticket 04: trace-zones-core

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (run as three steps, full output in `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/04-verification.txt`).

- `cargo fmt --check`: exit 0.
- `cargo clippy --all-targets -- -D warnings`: exit 0, no warnings.
- `cargo test`: exit 0. digiplot 77 passed; digiplot-core 220 passed (1 ignored sample writer); digiplot-mcp 18 unit + 4 stdio passed; 0 failed.

New tests: project (old Dataset and old Project load with no zones and write none; stamp JSON round trip in order; bad numbers refused), trace (rasterisation of rect, circle, stroke, order and erase, Crop clipping; each branch of the include/exclude rule on markers; include/exclude overlap in both stamp orders; erased include falls back to the whole area; include outside the Crop region ignored; line kept inside an include and cut by an exclude), ops (JSON round trip and readable errors of `add_zone` and `clear_zones`; each one undo step; no-op clear is no step; refusals change nothing; `auto_trace` uses only its own Dataset's zones), agent_view (green/red tint, erase, other Dataset untouched, partial region), export (zones and trace settings do not change the Export), headless (zones saved at once, undo, view with `zones_of`), MCP stdio (`add_zone`, `clear_zones`, `view` `zones_of`, project.json content, refusals, undo).

## Review Notes

Base commit: ed243a52ebf79285ae2a7d97e0270914646c703a.

Acceptance Criteria:
- Dataset zones: `Dataset.zones: Vec<ZoneStamp>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`) in `project.rs`; `ZoneStamp { mode: include|exclude|erase, shape }`, `ZoneShape` = `rect` (x, y, width, height), `circle` (cx, cy, radius), `stroke` (points, radius), tagged by `kind`. `Project::add_zone` validates (finite, positive sizes and radius, at least one stroke point; `ProjectError::BadZone`) and `clear_zones`.
- Rasterisation: `trace::rasterise_zones(stamps, crop, width, height) -> ZoneMask` stamps in order over the Crop region (else the whole image), pixel centre inside the shape, edges included, later stamp replaces, erase leaves the pixel open. `ZoneCell`, `ZoneMask::{cell, allows, any_include, region}` exported for ticket 05.
- Rule: `auto_trace_with_zones` (the old `auto_trace` is unchanged and uses no zones) masks the matched grid: no include in the mask means everything not excluded; any include means only included; excluded never. `AutoTrace` in `ops.rs` uses the target Dataset's zones and says so in its message. Tested headless.
- Operations: `add_zone {dataset, mode, shape}` and `clear_zones {dataset}`; MCP tools `add_zone` (flat arguments, checked per shape with readable errors) and `clear_zones`; `docs/mcp.md` has a Trace zones section and tool rows. `project_state` gains `zone_stamps` (omitted at 0).
- Old Projects and Export: tests above; the Export carries no zones.
- Agent view: `ViewRequest.zones_of: Option<DatasetRef>` (so it lost `Copy`), `view` tool arg `zones_of`, `render_agent_view_with_zones` tints include green and exclude red (translucent). `render_agent_view` is unchanged.

Decisions to confirm:
- "Any include" is judged on the rasterised mask over the Crop region (else the image), after erases. An include stamp wholly outside the Crop region or fully erased counts for nothing, so the whole Crop region is searched (documented in mcp.md, tested).
- The Agent view draws a Dataset's zones only when asked (`zones_of`); there is no "active Dataset" in headless mode. The GUI (ticket 05) keeps its own active-Dataset overlay.
- `PROTOCOL` stays 1 (new optional field and new Operation variants, as in ticket 02).
- Stamps are stored as `{"mode", "shape": {"kind", ...}}` (nested, not flattened) to avoid serde flatten with `deny_unknown_fields`.
- `auto_trace_with_zones` takes `(metric, tolerance)` as a tuple, the shape `Dataset::trace_settings` returns, to stay at clippy's 7-argument limit.

Changed after review: tests fixed against my own arithmetic (rectangle edges are inclusive, a test pixel sat on a grid line). The GUI crate compiled unchanged.

## Blockers / Challenges

None

## Commits

- 72a4e54 feat: Trace zones stored as stamps, include/exclude rule, zone Operations (ticket 04)

## Time Spent

13m (ticket-start.js to ticket-complete.js)
