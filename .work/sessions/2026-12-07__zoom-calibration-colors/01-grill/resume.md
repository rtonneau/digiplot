# Session: zoom-calibration-colors

**Date:** 2026-12-07T14:48:17.195Z
**Status:** Grill phase complete

## Problem Statement

Digitising is hard to do precisely and curves are hard to tell apart. There is no magnified view of the cursor while placing Calibration points or picking Points. A picked Point can only be moved by dragging. A scan that is slightly rotated is read as if its axes were exactly horizontal and vertical. Dataset colours are fixed by the palette index and can't be matched to the curve colours of the figure.

## Context & Constraints

- **Current behavior:** Calibration always works without rotation. x reads only the pixel x of X1/X2, y reads only the pixel y of Y1/Y2, and the Export writes `noRotation: true`. Dataset colours come from `PALETTE[index % 8]` in `overlay.rs`, so deleting a Dataset changes the colours of the ones after it. The canvas has a zoom and pan view but no magnifier. Points and Calibration points move only by drag, click, or a typed value.
- **Pain point:** Precise placement means zooming the whole canvas in and out. A rotated scan gives skewed values. Colours don't match the figure's curves, which makes checking harder.
- **Dependencies:** The Export must stay readable by LiterArthur's importer (`axesColl` + `datasetColl[].data[].value`). Adding WPD's `colorRGB` is allowed because the importer ignores unknown fields; note it in `docs/literarthur-interface.md`. Re-exporting an existing Project with Rotation correction off must give the same values (ADR 0003, `literarthur check` 1e-6). Every LiterArthur-facing behaviour stays in `digiplot-core`: Calibration maths, Dataset colour, Image colour extraction and Export. `digiplot-core` never depends on Slint (ADR 0001). Projects saved before this change must still open.
- **Tech stack:** Rust 2024 workspace. `digiplot-core` uses serde and the image crate. The `digiplot` binary uses the Slint UI (`ui/app.slint`, `main.rs`, `state.rs`, `view.rs`). The core history (`history.rs`) handles undo/redo.

## Success Metrics

- **Rotation correction:** a per-Project setting, off by default and off when an older `project.json` loads, toggled by a "Correct rotation" checkbox in the Calibration panel and undoable. When it is on, a synthetic plot rotated by a few degrees maps its Calibration points and known points back to their values within 1e-9. With axes exactly horizontal and vertical, on and off give the same values. If the axis directions are parallel, the change is refused with a message. The Export writes `noRotation: false` when it is on. With it off, an existing Project re-exports the same values.
- **Loupe:** a floating magnifier of about 160 px placed beside the cursor and flipped near the canvas edges. It shows the image, the Points, the Calibration crosses and a centre crosshair. It is visible in Calibrate and Pick modes, and in every mode when "Always show" is checked. A side-panel row "Loupe: off / 2× / 4× / 8×" sets it, 4× by default, relative to the current view. The setting isn't saved in the Project.
- **Dataset colour:** stored per Dataset in `project.json`. Older Projects get the palette colour by index when they load, and a colour stays with its Dataset after another one is deleted. The editor offers about 16 preset swatches, a `#rrggbb` field (invalid input is refused with a message), up to 8 Image colours and an eyedropper. The canvas, the Overlay and the Export's `colorRGB` all use the colour. A new Dataset starts with the first Image colour no other Dataset uses, and falls back to the palette.
- **Image colours:** a core function returns up to 8 distinct, non-grey colours from the Crop region (the whole image if there is none), ranked by pixel count. It is deterministic and unit-tested on a synthetic image.
- **Arrow-key nudge:** the arrow keys move the selected Point, or the selected Calibration point, by 1 screen px (1/zoom image px), and by 10 with Shift. Consecutive presses on the same target merge into one undo step. Any other edit or a change of selection ends the run.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass.

## Architecture & Approach

- **Core Calibration:** add `rotation_correction: bool` (`#[serde(default)]`) and a setter that validates, like the scale setters. With it on, `axes()` builds an oblique basis: u = X2−X1 and v = Y2−Y1 in pixels. The x value comes from the coefficient of (p − X1) along u in the (u, v) basis, interpolated between X1 and X2 (linear or log). The y value comes from the coefficient of (p − Y1) along v. `to_pixel` inverts this. A zero determinant (parallel axes) or a zero-length axis is refused. With it off, the current per-axis code path stays unchanged. The Export writes `noRotation` from the setting.
- **Core Dataset colour:** `Dataset.colour: Option<[u8; 3]>` (serde default). Loading fills a missing colour from the palette by index. Core functions set the colour (undoable through the history) and choose the starting colour of a new Dataset. The Overlay and the Export (`"colorRGB": [r, g, b, 255]`, WPD's shape, checked against the WPD source when the ticket is implemented) read the stored colour.
- **Core Image colours:** quantise the pixels of the Crop region into coarse RGB or HSV bins. Skip pixels with low saturation or near-black/near-white. Merge near-duplicate bins, then return the top 8 by count as `[u8; 3]`.
- **UI Loupe:** a clipped `Rectangle` in `ImageCanvas` holding a second `Image` at zoom×factor, a repeat of the markers and crosses, and a crosshair. It is positioned from the pointer coordinates the canvas already reports through `moved`.
- **UI colour editor:** in the Dataset panel, swatches, a hex field, an Image colour row (computed when the image or the Crop region changes) and an eyedropper button. The eyedropper arms a one-shot click on the canvas that reads the source pixel, then returns to the previous mode.
- **UI nudge:** handle the arrow keys in the existing `canvas-key` handler. The Rust side applies the move through core with a merge key, so a run of presses is one history entry.

## Assumptions & Trade-offs

- Rotation correction also absorbs slight skew (an affine, oblique-axis model). It doesn't handle perspective or non-linear distortion.
- Off by default keeps existing Exports stable (ADR 0004). Users must turn it on for each rotated scan.
- The Loupe magnification is relative to the view, not to image pixels, and it isn't saved in the Project.
- Image colours are a heuristic. Anti-aliased curve edges and light shading may produce near-duplicates, so they are merged. Greys and black are skipped, which means black curves are never suggested (the palette or the hex field covers them).
- The Export's text changes because of the `colorRGB` addition, but its values don't. LiterArthur ignores the field, so no change is needed there.
- Not doing: a native OS colour dialog, perspective correction, saving Loupe settings, or nudging several selected Points at once.

## Open Questions

- The exact WPD `colorRGB` shape (`[r, g, b, 255]` is expected) will be checked against the WebPlotDigitizer source or a real WPD export when the export ticket is implemented.

## Notes

- The user added colour suggestions from the image and arrow-key nudge during the grill.
- Glossary terms added: Rotation correction, Dataset colour, Image colour, Loupe. The Calibration entry was updated.
- ADR 0004: Rotation correction is opt-in per Project.
