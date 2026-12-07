# Implementation Plan

**Session:** zoom-calibration-colors
**Date:** 2026-12-07T14:55:20.988Z
**Estimated effort:** 1.5–2 days

## Strategy

Build core behaviour first, each piece with unit tests and its UI hook in the same ticket when the hook is small. The order is Rotation correction, then the stored Dataset colour (model, Overlay, Export), then Image colour extraction and the starting colour of new Datasets, then the colour editor UI, then the Loupe, and last arrow-key nudge with merged undo. Every ticket leaves `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` passing. No external blockers.

## Tickets Overview

- **Ticket 1:** Rotation correction: Calibration setting, oblique-basis maths, Export `noRotation`, and a "Correct rotation" checkbox.
- **Ticket 2:** Dataset colour stored per Dataset, filled in for older Projects, used by the canvas, the Overlay and the Export's `colorRGB`.
- **Ticket 3:** Image colour extraction in core, and the first unused Image colour as the starting colour of a new Dataset.
- **Ticket 4:** Colour editor in the Dataset panel: swatches, `#rrggbb` field, Image colour row and eyedropper.
- **Ticket 5:** Floating Loupe with the off/2×/4×/8× row and the "Always show" checkbox.
- **Ticket 6:** Arrow-key nudge of the selected Point or Calibration point, with a run of presses merged into one undo step.

## Sequencing Rationale

Ticket 1 stands alone in core and touches the Export first, while the Export tests are fresh. Ticket 2 changes the Dataset model and the Export again (`colorRGB`), and tickets 3 and 4 build on the stored colour. The Loupe (5) and the nudge (6) are UI work on the canvas and its key handler. They come last, so the marker and colour plumbing they reuse is already final.

## Risks & Mitigation

- **Risk:** Rotation correction changes the values of existing Exports. → **Mitigation:** keep the off path as its own code branch, and add a regression test showing that an unrotated Calibration gives identical values on and off, and that an existing fixture's Export is unchanged.
- **Risk:** the WPD `colorRGB` shape is wrong, so WPD can't reopen the file. → **Mitigation:** check WebPlotDigitizer's source or a real export before writing it, and test that the LiterArthur import test still passes.
- **Risk:** Image colour extraction is slow on large page images. → **Mitigation:** subsample, so at most about 250k pixels are read, and compute only when the image or the Crop region changes.
- **Risk:** the Slint Loupe is slow or hard to clip. → **Mitigation:** use one clipped Rectangle with a second Image element sharing the same source; no new texture per move.

## Assumptions

- The Slint version already in `Cargo.lock` supports `clip`, `source-clip` and the key codes for the arrow keys (`Key.LeftArrow`…). This will be checked when ticket 5 starts.
- Projects saved before this change load with Rotation correction off and palette colours by index.
- The GitHub flag is off for this project, so no session branch or PR.
