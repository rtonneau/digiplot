# Ticket 03: core-export-to

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core export`: exit 0. fmt and clippy clean; `cargo test -p digiplot-core export`: 40 passed, 0 failed (existing export/overlay tests plus the new `export_to_writes_the_checked_formats_byte_identical_to_the_project_export`, `export_to_writes_only_the_checked_formats`, `plan_lists_the_files_that_exist`, `base_names_are_validated`, `refused_input_writes_nothing`, `a_format_that_cannot_be_built_writes_no_file`).

Whole workspace, `cargo test`: exit 0 (digiplot 188, digiplot-core 341, digiplot-mcp 28 + 6, doc/other 1 + 0 passed; 0 failed).

Output kept in `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/verify.txt` and `workspace-test.txt`.

## Review Notes

Base commit for this ticket: 7371f09eb91fdf657b9ed32f89013c01e201c099 (tree clean at start). Review rounds: 0 (implementer pass only; nothing staged or committed).

Changes (unstaged): `crates/digiplot-core/src/export.rs`, `overlay.rs`, `lib.rs`.

- AC1, API: `plan_export_to(dest, base, ExportFormats)` returns an `ExportToPlan` (`targets` as `<base>.json`, `<base>.csv`, `<base>.overlay.png` for the checked formats, and `clashes` = those that exist already; writes nothing). `export_to(figure, figure_folder, dest, base, formats, layout)` plans, builds every file, then writes the checked formats (replacing clashes, which the caller confirms first) and returns the plan. `figure_folder` is the folder of the image copy, read only when Overlay is checked. Types: `ExportFormat`, `ExportFormats`, `ExportToPlan`, `ExportToError`, `BaseNameError`; all re-exported from lib.rs.
- AC2, refusals: `validate_base_name` refuses empty/blank, leading/trailing space, `/` `\`, anything holding `..`, Windows-invalid characters (`<>:"|?*`, control chars), trailing dot, Windows device names (`CON`, `NUL`, `COM1`... also before a dot), and over 200 characters. Beyond the ticket list, it also refuses `figure` / `project` (case-insensitive) so an Export into a Project folder cannot overwrite `figure.json` / `project.json` (same reserved set as `export_name`); say if ticket 04 wants that relaxed. No format, a destination that is not an existing folder, and a target that is a folder are refused too. All are checked before anything is written; all files are rendered before the first write, so an uncalibrated Figure or missing image also writes nothing (tested).
- AC3: temp-dir test compares the written `.json`, `.csv` (both layouts) and `.overlay.png` bytes with `save_export`, `export_csv` and `save_overlay` output for the same Figure.
- AC4: in-Project naming and content unchanged. `overlay_file_name` now calls the new `overlay_file_name_for(base)`; `save_overlay` uses the new `pub(crate) render_saved_overlay` (same render + same PNG writer). `save_export`, `export_csv`, `export_all` untouched. No MCP or UI changes.

Line endings: `cargo fmt` rewrote export.rs and lib.rs as LF; I converted both back to CRLF (verified with `file`, `cargo fmt --check` still clean). The commit-log is LF as found.

## Blockers / Challenges

None. One note: `cargo fmt` converts the files it touches to LF in this working copy, so run `file` on edited sources afterwards.

## Commits

- b4ed037 feat(core): Export-to API with base-name validation and clash list (ticket 03)

## Time Spent

6m (ticket-start.js to ticket-complete.js)
