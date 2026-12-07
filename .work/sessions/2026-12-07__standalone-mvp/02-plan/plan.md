# Implementation Plan

**Session:** standalone-mvp
**Date:** 2026-12-07T12:25:47.216Z
**Estimated effort:** 2–3 days

## Strategy

Build `digiplot-core` first, bottom-up, each ticket fully unit-tested: the model (Calibration, Datasets, metadata, Crop region, undo), then Project folder I/O, then the Export with its end-to-end check against the real `literarthur digitise`, then the Overlay. The Slint UI comes last in two tickets: the shell (open/save, canvas with pan/zoom, crop), then the digitising interactions (calibrate, pick, datasets, metadata, exports). The LiterArthur contract is proven before any UI exists.

## Tickets Overview

- **Ticket 1:** core model: Calibration (linear/log10), Datasets and Points, metadata with LiterArthur enums, Crop region, undo/redo.
- **Ticket 2:** core Project folder I/O: create from an image (copied in), save and reopen `project.json`.
- **Ticket 3:** core Export: WPD 4.x JSON, 6-significant floats, sort by x, figure slug, `literarthur digitise` command line; fixture plus `#[ignore]` end-to-end import test.
- **Ticket 4:** core Overlay PNG: cropped image, labelled Calibration points, Dataset markers, polylines and legend.
- **Ticket 5:** Slint UI shell: window, open image / open / save Project, zoomable and pannable image canvas, Crop region, Slint attribution.
- **Ticket 6:** Slint UI digitising: calibration mode and value entry, Datasets panel, add/move/delete Points with calibrated values, undo/redo, metadata panel, Export and Overlay buttons, command line display.

## Sequencing Rationale

Tickets 2–4 all consume the model of ticket 1. The Export (3) comes before the Overlay (4) because it is the LiterArthur contract and the highest risk. The UI (5, 6) only calls core APIs that are already committed and tested; 6 needs the canvas and coordinate mapping of 5.

## Risks & Mitigation

- **Risk:** Slint has no ready-made zoomable canvas with clickable markers → **Mitigation:** an image inside a transformed container with markers drawn from a model in image coordinates; the screen-to-image mapping lives in a small pure-Rust helper with unit tests.
- **Risk:** the scratch base misses something `literarthur digitise` needs (a card, a records file) → **Mitigation:** ticket 3 reads the CLI's folder resolution and builds the minimal base it requires; the test fails loudly rather than skipping.
- **Risk:** rounding or float formatting makes re-exports unstable → **Mitigation:** one formatting function, a byte-identical re-export test, and a save → reopen → export test.
- **Risk:** the Overlay needs text without a font dependency → **Mitigation:** draw labels with a small embedded bitmap font (`font8x8`, public domain) to avoid shipping a TTF.

## Assumptions

- `literarthur` is installed (`$LITERARTHUR_BIN` or PATH) for the `--ignored` test; plain `cargo test` needs no external binary.
- Slint's current stable release builds on Windows with the default backend (winit, femtovg/skia software fallback).
- The `image` crate covers PNG/JPEG decode and PNG encode; `rfd` provides native file dialogs.
