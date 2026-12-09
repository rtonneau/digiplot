# Implementation Plan

**Session:** extend snapping to datapoint markers
**Date:** 2026-12-09T15:20:55.401Z
**Estimated effort:** 1-2 days

## Strategy

Build the detection first in `digiplot-core` as a pure function with synthetic-image tests, then route the shared editor (Pick clicks, Point drags, Pick-mode preview, help strings) through it, then wire the two front ends: the desktop Slint app and the web app (wasm binding + TypeScript canvas). Each ticket leaves the workspace checks passing.

## Tickets Overview

- **Ticket 1:** Core point snap: colour-based snap to Marker symbol centres (strokes separated) or else the curve stroke centre line, with synthetic tests.
- **Ticket 2:** Shared editor: `snap_point` and a Pick-mode snap preview (Snap toggle, Alt, active Dataset), AddPoint/MovePoint through it, Pick hint and Shortcuts help updated.
- **Ticket 3:** Desktop app: Pick clicks, Point drags and hover snap; preview marker on canvas and Loupe; tooltip and README.
- **Ticket 4:** Web app: wasm binding and web canvas/Loupe preview in Pick mode, drags snap, tooltip and help; Vitest/node/Playwright coverage.

## Sequencing Rationale

The editor (2) needs the core function (1); both front ends (3, 4) consume the editor API from 2 and are independent of each other. Desktop before web because the desktop is the reference UI.

## Risks & Mitigation

- **Risk:** separating Marker symbols from connecting lines and error bars misfires (a thick line read as a symbol, a small symbol erased with the strokes) → **Mitigation:** stroke removal sized from the local stroke thickness, marker-size bounds, synthetic tests for each case, a check on a real figure; the preview shows the result and Alt bypasses.
- **Risk:** per-pointer-move cost (window scan + morphology) makes hover laggy → **Mitigation:** read only a bounded window around the pointer (radius capped, reach = radius + the largest Marker symbol size, capped), so cost does not grow with the image; a test on a large image checks the result only depends on the window.
- **Risk:** merge conflict in `editor/mod.rs` with the in-progress `lock-other-datasets-when-editing` session → **Mitigation:** keep editor changes in new functions/blocks; resolve at merge.

## Assumptions

- The active Dataset's colour, Colour metric and tolerance are reachable from the editor scene where Pick actions are resolved.
- The Calibration Snap and its tests stay unchanged; no settings format change.
- Web Playwright tests run against the dev server with `window.__digiplot`.
