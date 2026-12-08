# Session: ui-overhaul-multi-figure-projects

**Date:** 2026-12-08T15:00:32.167Z
**Status:** Grill phase complete

## Problem Statement

digiplot handles one plot image per Project and shows every panel at once. Users digitise papers with several figures, need numbers in other tools (CSV), have no way to report bugs, cannot see where the pointer is in pixels or values, must place X1 and Y1 separately even when they are the same origin pixel, and must choose a folder before they can start working. This session adds:

1. Help ▸ Report a bug, open to any user.
2. A pointer readout (pixels, plus values when calibrated) next to the Navigate/Crop mode bar.
3. Shared origin: X1 and Y1 can share one pixel.
4. A cleaner right side: a vertical toolbar whose items each show one panel (Calibration by default).
5. CSV export.
6. Drafts: new Projects start in `%LOCALAPPDATA%\digiplot` and move where the user chooses at the first Save.
7. Multi-Figure Projects with a Project view (a tree of Figures).
8. Export all for multi-Figure Projects.
9. Shared metadata prefilled into new Figures.

## Context & Constraints

- **Current behavior:** A Project is `<name>.digiplot/` with `project.json` (format 1: one image, crop, Calibration, Datasets, Metadata), `image.png|jpg` and the exports (ADR 0002). Opening, pasting or dropping an image creates the Project in the default Project folder setting, asking for a folder when it is unset. The right side shows a Digitise panel (Calibration, Datasets, point list) and a Metadata panel (View menu toggle) with Export JSON and Export Overlay buttons. A Calibration run is 4 clicks (X1, X2, Y1, Y2). Export is WPD JSON only. The status line is at the bottom; the view toolbar has Navigate/Crop/... modes and the Loupe. `digiplot-mcp` runs Operations headless on Project folders or live through the Control port (ADR 0005). Settings live in `%LOCALAPPDATA%\digiplot` (`settings.rs`).
- **Pain point:** Papers have several figures sharing the same paper metadata, retyped per Project. The right panel is crowded. Pixels and values under the pointer are invisible. The origin needs two clicks. Numbers can't leave the app as CSV. Starting work requires choosing a folder. Users have no bug-report path.
- **Dependencies:** The WPD JSON Export that LiterArthur imports must stay byte-for-byte the same per Figure (docs/literarthur-interface.md, ADR 0003). Everything LiterArthur-facing (model, format 2, migration, CSV, Export all) stays in `digiplot-core` with no UI dependency. Format-1 Projects must keep opening. The MCP Operations keep the same meaning headless and live. ADR 0004 (Rotation correction) and ADR 0006/0007 (zones, colour metric) still apply per Figure.
- **Tech stack:** Rust edition 2024 workspace; Slint UI (`crates/digiplot/ui/app.slint`, ADR 0001); serde/serde_json; `image`; `rfd` file dialogs; rmcp + tokio in `digiplot-mcp`. GitHub repo `rtonneau/digiplot` is public with issues enabled.

## Success Metrics

- A format-1 Project opens as a one-Figure Project with identical Export output; its next Save writes format 2 (`figures/<slug>/figure.json` + image + exports) and keeps `project.v1.json`; opening without saving changes nothing on disk.
- A Project with two or more Figures saves, reopens and exports each Figure's WPD JSON identical to a one-Figure Project with the same content; adding a Figure prefills the Shared metadata (Paper, Source, Record type, X condition, X unit, Y unit), and editing it in one Figure does not change another.
- Opening/pasting/dropping an image creates a Draft under `%LOCALAPPDATA%\digiplot\drafts\` written on every change, with no folder prompt; the first Save asks for a name and location and moves the folder; closing a Draft asks Save / Keep draft / Discard.
- With Shared origin on, a Calibration run takes 3 clicks and X1/Y1 share a pixel with separate values; turning it on moves Y1 onto X1 as one undo step.
- The pointer readout shows pixel coordinates over the image, and values (4 significant digits, scientific when |v| ≥ 1e4 or 0 < |v| < 1e-3) only when the Calibration is complete.
- Export CSV writes the long (`dataset,x,y`) or WPD layout, using the same 6-significant-digit values as the JSON; Export all writes every calibrated Figure's JSON, CSV and Overlay into a chosen folder (clashes suffixed `-2`), and lists skipped Figures.
- The right side shows a vertical toolbar (Project, Calibration, Datasets, Metadata, Export) with Calibration shown by default; clicking the active item collapses the panel.
- Help ▸ Report a bug opens `https://github.com/rtonneau/digiplot/issues/new` prefilled with version, OS and last error.
- MCP: every Operation accepts an optional `figure`; list_figures, add_figure, export_csv, export_all and shared origin work headless and live; `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.

## Architecture & Approach

**Core model (`digiplot-core`).** Split today's `Project` into a `Figure` (slug, image file and size, crop, Calibration, Datasets, Metadata, `shared_origin`) and a `Project` (name, Shared metadata, ordered Figures). Format 2 on disk (ADR 0008): `project.json` holds the name, the Shared metadata and the Figure list; each Figure lives in `figures/<slug>/` with `figure.json`, its image copy and its Exports. The slug is fixed at creation from the image stem (unique in the Project); the display name is the metadata figure name when set, else the stem. A format-1 file is read as a one-Figure Project; the next Save moves the image and exports into `figures/<slug>/`, writes format 2 and renames the old file `project.v1.json`. The two-writer guard (`ProjectFile`, `ProjectStamp`) covers `project.json` and the Figure files. Existing Operations, export, overlay and agent-view functions take a Figure (or a Project and a Figure index).

**Shared metadata.** Project-level fields Paper, Source, Record type, X condition, X unit, Y unit. A new Figure copies them in and then owns its copy. Editing a shared field in the Project view offers to apply the new value to the Figures still holding the old one.

**Shared origin.** A per-Figure Calibration setting. When on, the Calibration run is X1/Y1 (one click), X2, Y2; X1 and Y1 keep separate typed values but one pixel. Turning it on moves Y1 onto X1 in one undo step. The pixel→value mapping is unchanged (it reads the same four points).

**Drafts (ADR 0009).** New Projects are created in `%LOCALAPPDATA%\digiplot\drafts\<name>.digiplot` and saved after every change (no folder prompt). The first Save opens a save dialog (name + location, starting in the default Project folder setting), moves and renames the folder, and updates the tab and Recent Projects. After that, Save writes in place with no autosave. Closing a Draft asks Save / Keep draft / Discard (Discard deletes the folder). Recent Projects lists Drafts, marked as such.

**Undo.** One History per Project (tab), with whole-Project snapshots as today. Undoing a change to another Figure first switches to that Figure.

**UI (`crates/digiplot`).**
- A right vertical toolbar with Project · Calibration (default) · Datasets · Metadata · Export. Each item shows its panel; clicking the active item collapses the panel. The Metadata View-menu toggle is replaced.
- The Datasets panel holds the dataset list, point list, Auto-trace and zones.
- Project view: a tree Project → Figures → Datasets with point counts. Selecting a Figure shows it on the canvas. Add Figure (image / clipboard), rename, remove (confirmed). The Shared metadata fields are here too.
- A new **Project** menu in the menu bar: Add Figure from image…, Add Figure from clipboard, Export all…
- A pointer readout to the right of the Navigate/Crop mode buttons: `px X, Y`, plus `x … y …` when calibrated.
- Export panel: Export JSON, Export CSV with a layout choice (Long / WPD, a remembered app setting), Export Overlay, and Export all… (asks for a folder).
- Help ▸ Report a bug opens the browser on a prefilled GitHub new-issue URL (version, OS, last error message).

**CSV and Export all (core).** `export_csv(figure, layout)`, using the export order and 6-significant-digit values of the WPD JSON. `export_all(project, folder)` writes `<export-name>.json`, `.csv` and the Overlay PNG per calibrated Figure, suffixing clashes, and returns the skipped Figures with reasons.

**MCP (`digiplot-mcp`, core `control`/`ops`).** Every Operation takes an optional `figure`. Live, the default is the active Figure. Headless, the default is the only Figure; with several, the call fails with an error listing them. New tools: list_figures, add_figure, export_csv, export_all, and a shared-origin setting. Update `docs/mcp.md`, and add a note to `docs/literarthur-interface.md` that the Export per Figure is unchanged and where the Figure folders are.

## Assumptions & Trade-offs

- Assumes LiterArthur reads only the WPD Export, never `project.json`, so format 2 needs no LiterArthur change. The Export bytes per Figure stay identical (ADR 0003).
- Once rewritten as format 2, a Project no longer opens in older digiplot builds; the `project.v1.json` backup is the way back.
- Only Drafts autosave; saved Projects keep explicit Save.
- Shared metadata is copied, not inherited live. A later edit reaches other Figures only through the explicit "apply to Figures" offer.
- The bug report sends nothing itself: the user reviews and submits the issue on GitHub, so they need a GitHub account.
- NOT doing: reordering Figures, sharing one Calibration across Figures, filing issues from inside the app, autosave for saved Projects, a combined multi-Figure CSV.

## Open Questions

- None blocking. Implementation details left to the tickets: the exact Slint layout of the vertical toolbar and tree, and how old Drafts are cleaned up beyond Discard (they stay listed in Recent until discarded).

## Notes

- Glossary terms added: Figure, Draft, Shared metadata, Shared origin; Project updated. ADRs 0008 (format 2, migration on next Save) and 0009 (Drafts in LOCALAPPDATA).
- The pointer readout's number format (4 significant digits, scientific outside 1e-3..1e4) is display only; Exports keep 6 significant digits.
- Biggest files touched: `crates/digiplot-core/src/{project,io,export,ops,control}.rs`, `crates/digiplot/src/{main,state,tabs,control,settings}.rs`, `crates/digiplot/ui/app.slint`, `crates/digiplot-mcp/src/{tools,headless}.rs`.
