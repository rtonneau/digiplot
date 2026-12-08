---
bump: minor
floor: minor
---
- A Project can hold several Figures, each in its own folder under `figures/`. The Project view shows them as a tree, with Add, Rename and Remove Figure and a new Project menu.
- Shared metadata (Paper, Source, Record type, X condition, units) is copied into each new Figure. Changing it offers to update the Figures that still hold the old value.
- Project format 2: an older Project opens as before and is converted at its next Save, which keeps a `project.v1.json` backup. Exports are unchanged.
- New Projects start as Drafts in `%LOCALAPPDATA%\digiplot\drafts`, saved after every change. The first Save moves the Draft where you choose. Closing a Draft asks Save, Keep draft or Discard.
- The right side has a vertical toolbar (Project, Calibration, Datasets, Metadata, Export) that shows one panel at a time. Clicking the open item collapses it.
- CSV export in long (`dataset,x,y`) or WPD layout, and Export all, which writes every Figure's JSON, CSV and Overlay into one folder.
- An "X1 = Y1" (shared origin) Calibration option puts X1 and Y1 on one pixel, so a Calibration run takes three clicks.
- The pointer position is shown next to the mode buttons, in pixels and, once calibrated, in data values.
- Help ▸ Report a bug opens a prefilled GitHub issue.
- MCP: every tool takes an optional `figure`. New tools: `list_figures`, `add_figure`, `export_csv`, `export_all` and `set_shared_origin`.
- An Export named `figure` or `project` is now written as `figure-export.json` (or `project-export.json`), so it cannot overwrite the Project's own files.
