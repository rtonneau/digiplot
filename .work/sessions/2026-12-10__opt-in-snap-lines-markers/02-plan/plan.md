# Implementation Plan

**Session:** opt-in-snap-lines-markers
**Date:** 2026-12-10T07:47:51.493Z
**Estimated effort:** 1 day

## Strategy

Core first: a `SnapOptions { grid, lines, markers }` value, a `point_snap` that tries only the enabled targets and keeps symbol outlines out of the curve search, Grid for Points, and Calibration gated by Grid. Every caller moves to the new signatures in the same ticket, so the workspace keeps building. The desktop and web callers pass `SnapOptions::default()` for now. Then the desktop settings and UI, then the web settings, binding and UI, each with its help texts and tests.

## Tickets Overview

- **Ticket 1:** Core and editor: `SnapOptions`, the per-option Point snap (Markers, then Lines, then Grid), symbol outlines excluded from Lines, Calibration snap gated by Grid; callers updated with the default options.
- **Ticket 2:** Desktop: `snap_grid`, `snap_lines` and `snap_markers` settings with migration, three checkboxes next to Snap (toolbar and Settings), the options wired into every snap call and preview, the Grid preview kinds, and the help texts and README.
- **Ticket 3:** Web: the settings fields with migration, the `setSnapOptions` binding, three checkboxes (toolbar and Settings dialog), the preview kinds on the canvas, the help texts, and the binding node tests, Vitest and e2e updates.

## Sequencing Rationale

Both apps call the core editor, so the core API lands first and keeps both apps compiling with the default options. The desktop and web tickets are independent of each other and each depends only on ticket 1.

## Risks & Mitigation

- **Risk:** Excluding symbol pixels from the curve search also hides a connecting line where it runs through the symbol → **Mitigation:** exclude only the symbol body grown by the regrow margin; a test checks that a click on the connecting line outside the symbol still snaps to it.
- **Risk:** Lines off by default changes behaviour that existing tests expect (curve snap in Pick mode, desktop and web e2e) → **Mitigation:** tests that check curve snapping turn Lines on explicitly; new tests cover the defaults.
- **Risk:** Grid now pulls Points onto gridlines, which could surprise existing Pick tests near axes → **Mitigation:** run the full core, binding and web suites in each ticket, and fix the tests whose fixtures include lines.

## Assumptions

- PR #15 (Point snap) is on `main` (`bc4aa1c`) and is the base.
- No MCP or export change. `snap_to_line` is reused unchanged for Grid on Points.
