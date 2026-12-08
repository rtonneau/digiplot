# Project format 2: one subfolder per Figure, migrated on the next Save

_ADR 0008, recorded 2026-12-08 (session 2026-12-08__ui-overhaul-multi-figure-projects)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

A Project now holds several Figures (one per plot image of a paper), so `project.json` (format 2) keeps only the Project name, the shared metadata defaults and the ordered Figure list, and each Figure lives in `figures/<slug>/` with its own `figure.json` (Crop region, Calibration, Datasets, metadata), image copy and Exports. One `project.json` for everything and a parent folder of format-1 Projects were rejected: subfolders keep each Figure's evidence together and its file small, and one Project folder stays the unit a Tab, Recent Projects and the MCP tools open. A format-1 Project opens as a one-Figure Project and is rewritten as format 2 only at its next Save, the old file kept as `project.v1.json`, so merely opening one never changes the disk; once rewritten, older digiplot builds can no longer open it. The WPD Export LiterArthur reads is unchanged: still one file per Figure.
