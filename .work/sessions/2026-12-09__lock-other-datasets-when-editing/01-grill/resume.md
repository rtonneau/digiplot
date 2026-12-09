# Session: lock-other-datasets-when-editing

**Date:** 2026-12-09T15:12:28.781Z
**Status:** Grill phase complete
**Size:** Small

## Problem Statement

While editing a Dataset in Pick mode, a click on the figure near a Point of another Dataset selects that Point (and makes its Dataset active) instead of adding a Point to the Dataset being edited. Points of the other Datasets should be locked while picking: only the active Dataset's Points can be selected, moved or deleted. Applies to both the desktop app and the web page.

## Context & Constraints

- **Current behavior:** `hit_point` (`crates/digiplot-core/src/editor/mod.rs`) returns the nearest Point of the active Dataset if one is in reach, else the nearest Point of any other Dataset. `Drag::press` in Pick mode uses it to select/move a Point, and `Drag::release` uses it for right-click delete, so in Pick mode another Dataset's Point can be selected, dragged or deleted.
- **Pain point:** Adding Points close to another curve grabs that curve's Points and switches the active Dataset.
- **Dependencies:** Desktop (`crates/digiplot`) and web (`crates/digiplot-wasm` + `web/`) both go through `digiplot-core`'s `Drag::press` / `Drag::release`, so the fix lives in core only. Navigate mode keeps hitting every Dataset.
- **Tech stack:** Rust (digiplot-core editor), Slint desktop, wasm-bindgen web.

## Success Metrics

- In Pick mode, a left click near a Point of a non-active Dataset (and not near an active-Dataset Point) adds a Point to the active Dataset; the active Dataset does not change.
- In Pick mode, a drag starting on a non-active Dataset's Point pans instead of moving it; a right click on it deletes nothing.
- In Navigate mode, clicking a Point of any Dataset still selects it and makes its Dataset active.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass.

## Architecture & Approach

Split the hit test by mode in `digiplot-core`: Pick mode hit-tests only the active Dataset's Points (other Datasets are invisible to hit-testing), Navigate mode keeps the current active-first-then-others search. Implement as a flag/parameter on `hit_point` (or a sibling function) used by the Pick branches of `Drag::press` and the Pick right-click branch of `Drag::release`. Unit tests in the editor module cover the press/release cases.

## Assumptions & Trade-offs

- Locked = ignored by hit-testing in Pick mode; a click on a locked Point is treated as a click on empty canvas (adds a Point, or pans on drag).
- No visual change: locked Datasets are drawn as today (no dimming).
- Navigate mode is unchanged and stays a way to switch Dataset by clicking its Point.
- Zone and Calibrate modes are unaffected (they do not hit-test Points).

## Open Questions

N/A

## Notes

Decisions from the grill: Pick click near a locked Point adds a Point; Navigate keeps cross-Dataset selection; no dimming of locked Datasets.
