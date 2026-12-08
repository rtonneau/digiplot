# Implementation Plan

**Session:** ui-overhaul-multi-figure-projects
**Date:** 2026-12-08T15:12:03.837Z
**Estimated effort:** 4-5 days

## Strategy

Start with the risky core change, in three steps that each keep the workspace green:
1. Split the model into Project → Figures, with callers adapted and format 1 still on disk.
2. Add format 2 on disk, with v1 migration and the two-writer guard.
3. Add the Figure-level and Shared-metadata operations, and teach History which Figure each step changed.

Next, add the core exports (CSV, Export all). Then layer the UI: small independent pieces first (pointer readout, bug report), then the vertical side toolbar and its panels, then the Project panel (tree, Figure switching) and Figure management (add/rename/remove, Project menu, Shared metadata), which make several Figures usable. Shared origin and Drafts follow as separate behaviours. MCP multi-Figure support comes last, because it exposes everything built before it.

## Tickets Overview

- **Ticket 1:** Core Figure/Project split with every caller adapted (GUI, MCP, tests) and format 1 still read and written. The Figure export-name rule keeps today's file names.
- **Ticket 2:** Project format 2 on disk (`figures/<slug>/figure.json`). v1 is read, then migrated on the next Save with a `project.v1.json` backup. The two-writer guard covers all files, and a migrated Project's Export is byte-identical.
- **Ticket 3:** Core Project-level operations: add/rename/remove Figure, set a Shared metadata field, apply a Shared value to the Figures holding the old one. History records which Figure each step changed.
- **Ticket 4:** Core CSV export (long `dataset,x,y` and WPD layouts) and Export all into one folder (JSON, CSV, Overlay per exportable Figure, clash suffixes, skipped list).
- **Ticket 5:** Pointer readout (pixels, values when calibrated) next to the mode buttons, and Help ▸ Report a bug (prefilled GitHub new-issue URL).
- **Ticket 6:** Right vertical toolbar (Project, Calibration, Datasets, Metadata, Export): one panel at a time, Calibration by default, collapse on re-click. The Export panel has JSON, CSV (+ layout setting), Overlay and Export all.
- **Ticket 7:** Project panel tree (Project → Figures → Datasets with point counts), Figure switching with its own view, tab title and status naming the Project and the active Figure.
- **Ticket 8:** Figure management in the GUI: Add Figure (image / clipboard), rename, remove, a Project menu, Shared metadata fields with the "apply to Figures" offer, and undo/redo switching to the changed Figure.
- **Ticket 9:** Shared origin: a per-Figure setting, a 3-click Calibration run, and turning it on moves Y1 onto X1 in one undo step.
- **Ticket 10:** Drafts in %LOCALAPPDATA%\digiplot\drafts\, autosaved on every change. The first Save asks name + location and moves the folder. Closing asks Save / Keep draft / Discard. Drafts appear in Recent.
- **Ticket 11:** MCP multi-Figure: an optional `figure` on every Operation, plus list_figures, add_figure, export_csv, export_all and shared origin, headless and live; docs/mcp.md.

## Sequencing Rationale

Tickets 1–3 change the model every other ticket reads. They are split so each is reviewable alone: 1 is a pure restructuring with no on-disk change, 2 changes only the disk format, and 3 adds new operations. Ticket 4 needs the Figure type and the Figure folders of ticket 2.

Tickets 5–9 all edit app.slint:
- 5 is independent and small.
- 6 creates the panel structure that 7 and 8 (Project panel) and 9 (the Calibration panel checkbox) plug into. 6's Export panel calls ticket 4.
- 7 shows Figures before 8 lets the user change them, and 8 uses ticket 3's operations.

Ticket 10 changes project creation and Save; it is easier once multi-Figure folders exist. Ticket 11 exposes the Figure model, the exports and Shared origin to agents, so it goes last.

## Risks & Mitigation

- **Risk:** The model split breaks the byte-for-byte WPD Export LiterArthur relies on → **Mitigation:** keep `crates/digiplot-core/tests/literarthur_import.rs` and its fixture passing unchanged in every ticket. The Figure export-name rule keeps today's names (a migrated Figure's slug is the old Project name's slug). Ticket 2 tests that a v1 Project migrated to v2 exports identical bytes.
- **Risk:** Migration loses data or leaves a half-moved folder on a failed Save → **Mitigation:** write the new files first (tmp + rename), move the image and exports, and only then rename `project.json` to `project.v1.json`. Test a failure in the middle and a re-open from each state.
- **Risk:** The Draft move fails across drives (LOCALAPPDATA on C:, target elsewhere), where `fs::rename` does not work → **Mitigation:** fall back to copy-then-delete, and delete the Draft only after the copy is verified. Test it with a temp-dir move.
- **Risk:** The Slint UI rework regresses existing workflows (calibration, datasets, zones) → **Mitigation:** move panels without changing their callbacks, and keep the existing GUI state tests passing. Reviewers also run the app on a v1 Project (calibrate, add a dataset, trace, export).
- **Risk:** MCP tool signatures change for existing agents → **Mitigation:** `figure` is optional and defaults to the only or active Figure, so existing calls keep working on one-Figure Projects. Document this in docs/mcp.md.

## Assumptions

- LiterArthur reads only the WPD Export, never `project.json` (docs/literarthur-interface.md).
- `%LOCALAPPDATA%` is set on Windows; the existing config-dir fallback in `settings.rs` applies on other OSes.
- The `rfd` save dialog can return a `<name>.digiplot` folder path. The browser is opened with the OS default handler.
- Undo snapshots of a whole multi-Figure Project stay small, because the model holds no image data.
- Export all skips Figures that are uncalibrated or have no Points, and lists them with the reason. This makes the resume's "every calibrated Figure" precise: a calibrated Figure with no Points has nothing to export.
