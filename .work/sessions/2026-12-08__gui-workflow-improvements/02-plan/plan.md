# Implementation Plan

**Session:** gui-workflow-improvements
**Date:** 2026-12-08T08:31:20.566Z
**Estimated effort:** 4-6 days

## Strategy

Follow the Idea's milestone order: small layout win first, then core Auto-trace changes (colour metric, Trace zones) that the GUI and agents share, then zone painting, then the tabs refactor, the Live mode addressing that depends on tabs, and finally paste/drop, which depends on tabs and on Slint platform support.

## Tickets Overview

- **Ticket 1:** Layout: Metadata hidden behind View ▸ Metadata; toolbar with compact Loupe controls.
- **Ticket 2:** Colour metric in core: per-Dataset metric + tolerance, CIELAB ΔE default, `metric` in Operations/MCP, docs.
- **Ticket 3:** Colour metric in the GUI: tolerance slider + metric choice per Dataset, Settings ▸ Auto-trace defaults.
- **Ticket 4:** Trace zones in core: stamps on Dataset, rasterisation, include/exclude rule in Auto-trace, zone Operations and MCP tools.
- **Ticket 5:** Trace zone painting in the GUI: brush/eraser with radius, green/red overlay, undoable.
- **Ticket 6:** Tabs: many Projects per window, Start page, overflow menu, close/quit prompts, restore on restart.
- **Ticket 7:** Live mode addressed by Project: list tabs, optional Project on Operations, MCP tools, docs and stdio tests.
- **Ticket 8:** Paste and drop: Ctrl+V pasted Project, PNG/JPEG and `.digiplot` drops, switch to an already-open tab.

## Sequencing Rationale

Core changes (2, 4) precede their GUI tickets (3, 5) so the GUI only wires existing behaviour. Tabs (6) come after zones so the per-tab state carries the finished Project model; Live addressing (7) needs tabs; paste/drop (8) needs the Start page and tab opening from 6.

## Risks & Mitigation

- **Risk:** Tabs refactor touches most of `main.rs`/`state.rs`/`control.rs` → **Mitigation:** move per-Project state into one per-tab struct first, keep behaviour identical with one tab, then add the strip.
- **Risk:** `tolerance` meaning changes for agents → **Mitigation:** ADR 0007, `metric` parameter, `docs/mcp.md` and error messages updated in ticket 2.
- **Risk:** Slint 1.19.1 may not deliver Windows file drops or clipboard images → **Mitigation:** ticket 8 starts with a spike; fall back to a platform crate (e.g. `arboard`) and report if neither works.
- **Risk:** older `project.json` files → **Mitigation:** all new fields `#[serde(default)]`, load tests on existing fixtures.

## Assumptions

- Existing Projects and the Export stay byte-identical; `crates/digiplot-core/tests/literarthur_import.rs` keeps passing.
- Checks are `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
