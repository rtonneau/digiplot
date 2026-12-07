# Session: add mcp capabilities to have an AI assisted digitization work

**Date:** 2026-12-07T18:41:27.433Z
**Status:** Grill phase complete

## Problem Statement

digiplot can only be driven by a human with a mouse. An AI agent cannot open a Project, see the figure, calibrate the axes, pick or trace curves, or write the Export, so AI-assisted digitisation (for LiterArthur records) is impossible. Picking curves by hand is also slow when a curve has a clear colour that the machine could follow.

## Context & Constraints

- **Current behavior:** `digiplot-core` holds the whole Project model (Calibration, Datasets, Points, metadata, History, Export, Overlay) with no UI; the `digiplot` Slint binary drives it through `state.rs` (pure interaction logic) and `main.rs`. Release builds are `windows_subsystem = "windows"` (no console). There is no MCP server, no control port, no automatic curve or axis finding.
- **Pain point:** no programmatic access for agents; every Point and Calibration point is placed by hand.
- **Dependencies:** keep every LiterArthur-facing behaviour in `digiplot-core` (AGENTS.md); keep the Export (WPD JSON subset, ADR 0003) and the Project format unchanged; digiplot never writes into LiterArthur (the agent runs `literarthur digitise` itself); `digiplot-core` never depends on Slint (ADR 0001) and now also not on rmcp/tokio.
- **Tech stack:** Rust 2024 workspace; Slint 1.19 UI; `image` 0.25 in core; new crate `crates/digiplot-mcp` with `rmcp` (=3.12.1, as egui-rad-builder on this machine: `server`, `macros`, `transport-io`) and `tokio`; base64 PNG image content for the Agent view. Precedent: the ArtCraft apps' `cli mcp` live (`--connect <port>` to an app started with `--control <port>`) / headless convention behind mcp-hub.

## Success Metrics

- `digiplot-mcp` (headless) lets an agent, over stdio MCP, create a Project from an image, see an Agent view, detect axes and ticks, set the Calibration, add Datasets, auto-trace or add Points, set metadata, undo/redo, and export: the Export and Overlay are written in the Project folder and the tool returns the `literarthur digitise …` line; every change is saved to `project.json` at once. Covered by an MCP stdio integration test.
- `digiplot --control 7994` + `digiplot-mcp --connect 7994` (Live mode): the same Operations change the open window, each as one undoable History step (Ctrl+Z reverts an agent step), the Project becomes dirty and is saved by the `save` tool or the user. The control-port dispatcher is tested without Slint.
- Auto-trace (line: sampled at snap-x values, else N points even in data x, log-even on a log axis; markers: blob centroids) and Axis detection (frame lines + tick pixels) give correct results on synthetic plot images in core unit tests; Auto-trace replaces a Dataset's Points in one undo step (agent: `replace: true` required when non-empty; GUI: confirmation).
- The GUI has a Trace control in the Dataset panel (Line/Markers, N) and snaps a Calibration-run click to the nearest detected tick within ~8 screen px (Alt suppresses the snap).
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass; `docs/mcp.md` documents the tools and both modes.

## Architecture & Approach

- **ADR 0005:** a separate stdio MCP binary `digiplot-mcp` (crate `crates/digiplot-mcp`, rmcp + tokio). Headless mode works on Project folders; Live mode (`--connect <port>`) forwards the same Operations as JSON lines over TCP (127.0.0.1 only, default port 7994; 7979 and 7990–7993 are taken by ArtCraft apps) to a GUI started with `digiplot --control <port>`, which applies each Operation through its History on the UI thread and replies.
- **digiplot-core gains:** the Operation vocabulary (serde enum + apply to a `History`, no async); the Agent view renderer (PNG of a region at a zoom with a labelled pixel grid and the current Calibration points and Points); Axis detection (plot frame axis lines and tick marks); Auto-trace (line and markers, from the Dataset colour with a tolerance, within the Crop region and the detected frame, excluding the axis lines).
- **Tools (sketch):** `open_project`, `new_project` (from an image), `project_state` (Calibration, Datasets, Points with values, metadata), `view`, `set_crop`, `detect_axes`, `set_calibration` (four pixels + values + scales), `set_rotation_correction`, `add_dataset` / `rename_dataset` / `recolour_dataset` / `remove_dataset`, `image_colours`, `add_points` / `move_point` / `remove_point`, `auto_trace` (`line|markers`, N, tolerance, `replace`), `set_metadata`, `undo` / `redo` / `save`, `export` (Export + Overlay + the `literarthur digitise` line).
- **Headless:** every change saved at once; undo/redo in memory for the server's lifetime.
- **Live:** saving follows the GUI's dirty rules plus a `save` tool.
- **Two-writer guard:** each saver records `project.json` as loaded; if it changed on disk since, headless refuses (hint: use Live mode) and the GUI asks before overwriting.
- **GUI:** `--control <port>` flag; Trace control in the Dataset panel with confirmation before replacing a non-empty Dataset; tick snap in a Calibration run (Alt to suppress).
- **At finish:** with the user's confirmation, register `digiplot` in the mcp-hub overlay with live (`--connect 7994`) and headless modes.

## Assumptions & Trade-offs

- Not doing: suggestions/ghost layer for agent edits (agent edits apply directly, undoable); Point provenance (the Overlay compared with the PDF page by a human stays the check, as LiterArthur's `verified` rule requires); any Export or Project format change; digiplot running `literarthur digitise`; auto-calibration of values (values come from tick labels the model reads; only tick pixels are detected).
- The control port is localhost-only with no authentication, like the ArtCraft apps.
- Auto-trace relies on a distinct curve colour; black curves near axes may need a Crop region or a manual pass.
- Live and headless together roughly double the work compared with headless only; accepted.

## Open Questions

- Default colour tolerance and tick-detection thresholds are tuned on synthetic images during implementation; real scanned figures may need adjustment.

## Notes

- Glossary terms added: Operation, Headless mode, Live mode, Control port, Auto-trace, Axis detection, Agent view. ADR 0005 records the server shape.
- egui-rad-builder (`C:\DEV\RUST\egui-rad-builder`, `src/mcp/`, `tests/mcp_stdio.rs`) is the local rmcp pattern to follow.
