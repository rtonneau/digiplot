# Session: gui-workflow-improvements

**Date:** 2026-12-08T08:24:59.145Z
**Status:** Grill phase complete

## Problem Statement

Using digiplot on a paper with several figures is slow, and Auto-trace is hard to control. One window holds one Project, so moving between figures means closing one and opening another. An image only comes in through File ▸ Open image… (no clipboard paste, no drag and drop). Auto-trace searches the whole Crop region and cannot be steered toward or away from parts of the image, so curves of a similar colour, legends and labels get in. Colour matching is strict (Euclidean RGB distance, fixed tolerance 60, not adjustable in the GUI), so close shades of a curve's colour are missed. The Metadata panel and the Loupe settings take side-panel space for things set rarely.

## Context & Constraints

- **Current behavior:** one Project per window (`main.rs`, `state.rs`, Live control in `control.rs`); Open image only; Auto-trace (`digiplot-core/src/trace.rs`) matches Euclidean RGB within `DEFAULT_TOLERANCE` 60 over the Crop region; the GUI always passes `tolerance: None`; Metadata and Loupe groups sit in the side panel. Undo is whole-Project snapshots (`history.rs`). A save-time check warns when `project.json` was changed by another program (`main.rs`).
- **Pain point:** switching figures, importing images, and keeping Auto-trace on one curve all cost the user time.
- **Dependencies:** the Export (WPD JSON subset) must not change, so LiterArthur's importer is unaffected. Every LiterArthur-facing and agent-facing behaviour (Operations, Auto-trace, zones, colour metric) stays in `digiplot-core`. The Control protocol, `digiplot-mcp` tools, `docs/mcp.md` and `crates/digiplot-mcp/tests/mcp_stdio.rs` change together. Projects saved before this session must still load.
- **Tech stack:** Rust workspace (edition 2024), Slint 1.19.1 (winit backend, `DataTransfer`, drag-and-drop item), `image` crate, rmcp/tokio in `digiplot-mcp`, std::net Control port in core.

## Success Metrics

- Several Projects open as tabs in one window, each with its own Save, undo/redo and dirty mark; `+` opens a Start page; closing or quitting asks about each unsaved Project; the open tabs and the active tab come back after a restart (a missing folder is skipped with a notice); tabs shrink to a minimum width, then a ▾ menu lists them all.
- Ctrl+V creates a `pasted-<timestamp>.digiplot/` Project (image saved as PNG) in the default Project folder (asking for one if unset); dropped PNG/JPEG files become Projects and dropped `.digiplot` folders (or their `project.json`) open; an already-open Project switches to its tab; on an empty Start page the import fills that tab.
- Each Dataset has include (green) and exclude (red) Trace zones painted with an adjustable round brush and eraser; Auto-trace searches the whole Crop region with no include zone, only include zones otherwise, and never exclude zones; only the active Dataset's zones show and apply; painting is undoable and saved; the same rule holds headless, live and GUI.
- Auto-trace matches by the Dataset's Colour metric (CIELAB ΔE by default, or RGB distance) and tolerance, set by a slider next to Trace; a curve drawn in close shades traces fully under ΔE; Settings ▸ Auto-trace sets defaults for new Datasets (metric, tolerance, kind, N).
- Agents can list open tabs and send Operations to a named Project (including a background tab); an Operation without a Project acts on the active tab; agents can add/clear zones (rect, circle, brush stroke) and pass `metric` to `auto_trace`.
- The Metadata panel is hidden by default behind a remembered View ▸ Metadata toggle; a thin toolbar under the menu bar holds the Loupe controls (Off/2×/4×/8×, always on), which leave the side panel.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass; the Export of an existing Project is byte-identical.

## Architecture & Approach

- **Layout:** View ▸ Metadata toggle (saved in Settings); a toolbar row under the menu bar, above the tab strip, with a segmented Loupe zoom control and an always-on toggle.
- **Colour metric (ADR 0007):** `Dataset` gains `metric` (ΔE | RGB) and `tolerance`, both optional in JSON (missing → ΔE and its default). Defaults: ΔE 10, RGB 60. Switching a Dataset's metric resets its tolerance to that metric's default. Trace converts pixels to CIELAB for ΔE. `auto_trace` Operation gains optional `metric`; `tolerance` means the Dataset's/passed metric, ΔE by default (documented break in `docs/mcp.md`, error texts and tests; no migration since no Project stored a tolerance). Settings ▸ Auto-trace holds defaults for new Datasets; headless uses core defaults.
- **Trace zones (ADR 0006):** `Dataset` gains an ordered list of stamps (brush stroke = centre points + radius, rectangle, circle; each include, exclude or erase), stored in `project.json`, missing → none. A core function rasterises them in order over the Crop region into include/exclude masks; Auto-trace applies the rule (no include → whole Crop region; any include → only include; exclude always removed). Operations add a stamp (rect, circle or stroke) or clear a Dataset's zones, each one undoable step. The GUI paints strokes with an adjustable-radius brush (include, exclude, eraser) and draws the active Dataset's zones as translucent green/red.
- **Tabs:** the window holds a list of tabs, each a Project with its own History, path, dirty state and view; an empty tab shows the Start page (drop zone, Open image…, Paste, Open Project…, Recent Projects). Open tabs and the active tab are kept in Settings and reopened fresh from disk at start; the existing save-time changed-by-another-program check stays the only guard (no locking).
- **Live mode by Project:** the Control protocol gains a list-tabs request and an optional Project (folder) on each Operation; with none, the active tab is used. `digiplot-mcp` tools gain the matching parameter and a list-tabs tool; `docs/mcp.md` and `mcp_stdio.rs` updated.
- **Paste and drop:** first verify that Slint 1.19.1 on Windows (winit) delivers file drops and clipboard images; otherwise add a platform crate. Paste and Drop create or open Projects as described in Success Metrics.

Milestone order: Layout → Colour metric → Trace zones in core → Zone painting → Tabs → Live mode by Project → Paste and drop.

## Assumptions & Trade-offs

- Zones are stored as stamps, not a pixel mask: small, move with the Dataset, fit whole-Project undo snapshots, one format for GUI and agents (ADR 0006).
- The `tolerance` meaning change is a documented break rather than a migration (ADR 0007).
- No limit on open tabs; no lock files; a Project open in two windows relies on the existing save-time check.
- Not doing: changes to the Export format, zones on non-active Datasets being drawn or used, a tolerance conversion between metrics.

## Open Questions

None from the grill. Milestone 7 depends on confirming Slint's Windows file-drop and clipboard-image support.

## Notes

Promoted from Idea `gui-workflow-improvements` (`.work/idea/gui-workflow-improvements.md`, status planned). Glossary terms added: Tab, Start page, Trace zone, Colour metric. ADRs 0006 (trace zones as stamps) and 0007 (colour metric per Dataset). Risks carried from the Idea: the one-Project-per-window assumption makes Tabs the largest refactor; Control protocol and MCP changes need `docs/mcp.md` and stdio tests updated together; restored tabs vs the file-changed check (settled: load fresh, keep save-time check).
