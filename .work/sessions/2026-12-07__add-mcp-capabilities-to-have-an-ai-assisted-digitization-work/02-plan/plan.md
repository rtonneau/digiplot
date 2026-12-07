# Implementation Plan

**Session:** add mcp capabilities to have an AI assisted digitization work
**Date:** 2026-12-07T19:12:07.319Z
**Estimated effort:** 3-4 days

## Strategy

Build bottom-up: first the UI-free pieces in `digiplot-core` (Operations with the two-writer guard, Agent view, Axis detection, Auto-trace), each unit-tested on synthetic images; then the headless `digiplot-mcp` server on top of them; then the GUI control port and Live mode, which reuse the same Operations; then the GUI's own Trace control and tick snap; docs last. No blocker: rmcp 3.12.1 already builds on this machine (egui-rad-builder).

## Tickets Overview

- **Ticket 1:** core Operation vocabulary applied through History, a serializable Project state summary, and the two-writer guard on save.
- **Ticket 2:** core Agent view renderer (region PNG at a zoom with a labelled pixel grid and the current marks).
- **Ticket 3:** core Axis detection (frame axis lines and tick pixels) and its Operation-free query.
- **Ticket 4:** core Auto-trace (line sampled at snap-x / N even, markers as blob centroids) as an Operation replacing a Dataset's Points.
- **Ticket 5:** `digiplot-mcp` crate: headless stdio MCP server with every tool, saving at once, stdio integration test.
- **Ticket 6:** Live mode: `digiplot --control <port>` listener and dispatcher, `digiplot-mcp --connect <port>`, GUI two-writer guard.
- **Ticket 7:** GUI Trace control in the Dataset panel and tick snap in a Calibration run (Alt suppresses).
- **Ticket 8:** `docs/mcp.md`, AGENTS.md layout, README notes.

## Sequencing Rationale

Tickets 2-4 depend on ticket 1's Operation enum (trace is an Operation; view and detection are queries the tools need). Ticket 5 needs 1-4 to expose all tools. Ticket 6 reuses ticket 5's tool layer with a remote executor and the GUI applying Operations. Ticket 7 needs the core helpers (3, 4) and touches the same GUI files as 6, so it comes after. Docs last, when the tool list is final.

## Risks & Mitigation

- **Risk:** Axis detection or Auto-trace thresholds fail on real scans → **Mitigation:** caller-adjustable tolerance; detection returns candidates, the model or user still decides; tests on synthetic images with antialiasing and noise.
- **Risk:** rmcp/tokio version clash or API drift → **Mitigation:** pin `rmcp = "=3.12.1"` with the feature set egui-rad-builder uses and follow its `src/mcp/mod.rs`.
- **Risk:** Live mode threading: TCP requests arrive off the Slint UI thread → **Mitigation:** the listener thread hands each request to the UI thread with `slint::invoke_from_event_loop` and waits on a channel for the reply; the dispatcher itself is a pure function over the app's History, tested without Slint.
- **Risk:** headless and GUI writing the same `project.json` → **Mitigation:** two-writer guard (ticket 1 core, ticket 6 GUI).

## Assumptions

- The Export and Project formats stay unchanged (no new fields in `project.json`).
- Port 7994 is free on this machine; the port is configurable on both sides.
- Registering in mcp-hub happens at `/gps finish`, after the user confirms.
