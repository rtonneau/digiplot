# Implementation Plan

**Session:** marker-points-snap-empty-and-right-panel-nav
**Date:** 2026-12-10T11:44:08.319Z
**Estimated effort:** 1 day

## Strategy

1. Change the Pick rules once, in digiplot-core:
   - a click needs a colour match (Markers or Lines) or it is refused with a reason,
   - Grid no longer applies to Points,
   - Point drags are never snapped.
   
   Wire both callers (desktop and wasm binding) in the same ticket so the workspace keeps building.
2. Restructure the web right panel into a desktop-style side bar, and move the Markers and Lines boxes into Datasets.
3. Add the Eyedropper to the binding and the web Datasets panel.

## Tickets Overview

- **Ticket 1:** Core Pick rules (colour match or refusal with a status reason, no Grid for Points, unsnapped Point drags), wired into the desktop and the wasm binding.
- **Ticket 2:** Web side bar (Project, Calibration, Datasets, Metadata, Export; one panel at a time), with panels regrouped and the Markers and Lines Snap boxes moved into Datasets.
- **Ticket 3:** Web Eyedropper: binding calls, plus a button in the Datasets panel that sets the active Dataset colour from an image click.

## Sequencing Rationale

- Ticket 1 changes `snap_point_action` and its preview helpers, which both front ends call. It must land first and update both callers together.
- Ticket 2 creates the Datasets panel group that ticket 3's Eyedropper button goes into.
- Ticket 3 needs only the binding and that panel.

## Risks & Mitigation

- **Risk:** Desktop and web e2e tests rely on clicks adding Points on blank pixels or Grid lines. → **Mitigation:** Ticket 1 updates those tests to click on coloured pixels or hold Alt. Run the full `cargo test` and the Playwright e2e.
- **Risk:** The web e2e locate panels that are now hidden behind side-bar items. → **Mitigation:** Ticket 2 gives each side-bar item a `data-testid`, and updates the e2e to open the right item before using its panel.
- **Risk:** The refusal message diverges between the two front ends. → **Mitigation:** The reason-to-text mapping lives in core, and both front ends display it as is.

## Assumptions

- Snap settings keep their names and storage. Grid stays a setting, used by Calibration only.
- MCP Operations and Auto-trace are untouched.
- The desktop layout is unchanged apart from tooltip and Settings wording.
