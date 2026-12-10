# Implementation Plan

**Session:** marker-list-clear-dataset
**Date:** 2026-12-10T08:45:02.183Z
**Estimated effort:** 3 days

## Strategy

Start in `digiplot-core`, where all behaviour lives. First, one shared Marker symbol detector that fixes the thin-ring snap failure. Then Clear points end to end (core Operation, MCP, desktop, web), which is small and independent. Then the Marker list model and its Operations. Next, Snap on the list plus Marker mode in the editor; that ticket adds the minimal mode arms in the desktop and wasm crates, so the workspace keeps building. The MCP tools follow, and the desktop and web UIs come last, each on top of the committed core API. Detect is synchronous, like one Auto-trace pass on one image. Ticket 3 measures it, and a measurement over 300 ms stops the session for a scope decision rather than adding a worker path silently.

## Tickets Overview

- **Ticket 1:** Shared marker detector in core that closes small outline gaps; point snap and Auto-trace Markers both use it; regression test from an anti-aliased 2 px ring at ΔE 15.
- **Ticket 2:** Clear points: core Operation `clear_points` (one undo step), MCP tool, and a "Clear points" button with a confirmation in the desktop and web apps.
- **Ticket 3:** Marker list model and Operations in core: an optional Dataset field, plus detect / add by box / remove / to Points, and the read side.
- **Ticket 4:** Snap's Markers option uses the Marker list when present; `Mode::Marker` in the editor (box drag adds, click selects), with the minimal arms and hint text in the desktop and wasm crates.
- **Ticket 5:** MCP tools for the Marker list (`detect_markers`, `list_markers`, `add_marker`, `remove_marker`, `markers_to_points`), headless and live, and `docs/mcp.md`.
- **Ticket 6:** Desktop UI: Points | Markers toggle, Markers view (Detect, Add as Points, Remove, select to pan), Marker mode button, listed markers drawn on the canvas.
- **Ticket 7:** Web app: the same Marker list UI and Marker mode through `digiplot-wasm`, with Vitest, node and Playwright coverage.

## Sequencing Rationale

Ticket 1 comes first because Detect and the boxed-centroid computation (ticket 3) reuse the shared detector. Ticket 2 depends only on existing code, and it settles the confirmation pattern in both UIs before tickets 6 and 7 add more buttons. Ticket 3 defines the model and Operations. Ticket 4 builds Snap and the editor mode on that model. Ticket 5 is the thinnest consumer of tickets 3 and 4, and it checks the Operation API before the UI work. Tickets 6 and 7 are independent of each other and build on 3 and 4.

## Risks & Mitigation

- **Risk:** the shared detector changes Auto-trace Markers results. A curve with markers on it is no longer one large blob, and existing trace tests may assert the old centroids. → **Mitigation:** run the full trace test suite in ticket 1. Update only the assertions whose new result is more correct, and say why in the commit.
- **Risk:** gap closing merges neighbouring same-colour symbols or a symbol with a near-parallel curve. → **Mitigation:** close with radius 1 (bridges gaps of up to 2 px). Keep the existing point_snap tests (two touching symbols, curve beside a symbol) passing, and add a test that two rings with a 3 px gap between their outlines stay two symbols.
- **Risk:** the Project format change breaks older files or the Export. → **Mitigation:** the field is optional with `serde(default, skip_serializing_if)`. Add a round-trip test, a test that a Project with no markers loads, and keep `crates/digiplot-core/tests/literarthur_import.rs` passing unchanged.
- **Risk:** Detect is too slow to run synchronously on the UI thread or the web main thread. → **Mitigation:** ticket 3 measures it in release mode on a 900×700 image and records the number in its commit log. Over 300 ms, the session stops for a scope decision (a worker path is a new ticket).
- **Risk:** a new `Mode` variant breaks exhaustive matches in other crates. → **Mitigation:** ticket 4 adds the arms in `crates/digiplot/src/main.rs` and `crates/digiplot-wasm/src/lib.rs`, and verifies at workspace level.

## Assumptions

- The Auto-trace search area (`search_bounds`, `rasterise_zones`) can be reused for Detect without changing its behaviour for Auto-trace.
- The existing History gives one undo step per Operation, so every Marker list change is undoable without new history code.
- The desktop and web apps already have a confirmation-dialog pattern, or a simple one can be added locally (desktop: a Slint popup; web: the same modal style as the existing dialogs).
