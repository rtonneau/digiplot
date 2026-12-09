# Implementation Plan

**Session:** open-folder-empty-start-calibration-snap
**Date:** 2026-12-09T09:16:45.214Z
**Estimated effort:** 2 days

## Strategy

Ship the three features as independent slices, smallest first: the opt-in tab reopening (settings + start), then the Export panel (open buttons, then the Export to… core, then its dialog), then Snap (core detection with synthetic-image tests, then click/drag snapping with the toggle, then the hover preview), and finally the help surfaces (Help ▸ Shortcuts, README, hints) once every behaviour they describe exists. No blockers: all code is in this repository; export file content and in-Project names stay as they are. The changelog is written by /gps finish from the session's fragment, not by a ticket.

## Tickets Overview

- **Ticket 1:** "Reopen last tabs at start" setting (default off, old settings files too); start on an empty Start page unless it is on.
- **Ticket 2:** Export panel: Open Figure folder and Open export folder (the tab's Export folder, set by Export all…), with an OS folder opener.
- **Ticket 3:** Core Export to: target paths for a base name and formats, clash list, base-name validation, writing; content identical to in-Project exports.
- **Ticket 4:** Export to… dialog in the GUI on top of ticket 3: formats, CSV layout, folder + Browse…, base name, overwrite confirmation; sets the Export folder.
- **Ticket 5:** Core line/crossing snap detection in `digiplot-core` with synthetic-image tests.
- **Ticket 6:** GUI Snap on click and drag: `snap` setting (on by default), View toolbar toggle, Calibration click and cross drag through the core function, Alt places freely.
- **Ticket 7:** Snap hover preview on canvas and Loupe, following Alt and the toggle.
- **Ticket 8:** Help: Help ▸ Shortcuts dialog, README "Using the app", Calibrate status line and Calibration panel hint about Snap and Alt.

## Sequencing Rationale

Tickets 1–4 and 5–7 are independent features. Ticket 2 introduces the per-tab Export folder and the folder opener that ticket 4 reuses; ticket 3's tested core comes before ticket 4's UI. Ticket 5 provides the core function ticket 6 wires into clicks and drags, and ticket 7 adds the preview on top of working snapping, so reverting the preview never loses the snap. Ticket 8 documents the final behaviour of all the others, so it comes last.

## Risks & Mitigation

- **Risk:** Line detection snaps to curve stretches or misses faint/dashed gridlines on real scans → **Mitigation:** synthetic tests for light-grey, dashed, thick lines and sloped curves; a manual check on a real figure in ticket 7; hover preview shows the target before the click; Alt bypasses; toggle turns it off.
- **Risk:** Hover preview recomputes detection on every pointer move and lags on large images → **Mitigation:** the core function only scans a window around the cursor (tested in ticket 5), no full-image pass.
- **Risk:** Slint does not give modifier state on pointer moves, so the preview cannot follow Alt → **Mitigation:** ticket 7 tracks Alt from canvas key press/release events as well; worst case the preview ignores Alt and only the click honours it (reported in the ticket).
- **Risk:** Turning reopen off for existing users hides their open Drafts → **Mitigation:** quit still asks Save / Keep / Discard and kept Drafts stay in Recent Projects; that code path stays unchanged.

## Assumptions

- Windows is the main target; opening a folder uses `explorer` there and `xdg-open` / `open` elsewhere, without a new crate unless one is clearly simpler.
- Slint 1.19 can show an in-window dialog overlay, as the existing Settings and draft-question dialogs do.
- Export to… writes through the same core functions as the in-Project exports.
- "Open Figure folder always enabled" in the resume means whenever the tab has a Project (the whole Export group is disabled on a Start page tab, as today).
