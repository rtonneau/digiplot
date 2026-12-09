# Ticket 04: export-to-dialog

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (after `cargo fmt`), exit 0. fmt and clippy clean; all workspace tests pass (digiplot 191, digiplot-core 341, plus the other suites: 1, 28, 6 passed; 0 failed), including the new `state::tests::export_to_starts_in_the_export_folder_else_the_figure_folder`, `export_to_starts_with_the_figures_export_name` and `export_to_texts_name_the_files`. Full output: `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/ticket04-verify.txt`.

Gap: the dialog itself (Slint layout, Browse..., the Overwrite / Cancel flow) was not driven in a running window; it compiles and its decisions are in tested state.rs helpers, but the clash/refusal flow in main.rs (`App::export_to`) has no automated test.

## Review Notes

Base commit: b8f9e0cdccb78410965be9e4e055345422078cb2. Review rounds: 0 (implementer only; no review yet).

- Export panel has **Export to...** (app.slint), which calls `App::open_export_to`: fills the dialog with all three formats checked, the folder (`state::export_to_default_folder`: tab Export folder, else Figure folder), the name (`state::export_to_default_name` = `export_name`) and shows `export-to-dialog` (in-window PopupWindow, same style as Settings/Rename). The dialog has JSON/CSV/Overlay checkboxes, the CSV layout (Long/WPD buttons bound to the saved `csv-layout` setting via `csv-layout-set`), a Folder field with Browse... (rfd `pick_folder`, `Ctx::export_to_browse`) and an editable Name field.
- Export: `App::export_to` calls `plan_export_to` first. A refusal (bad name, no format, missing folder, target is a folder, empty folder text) is shown in the dialog (`export-to-error`) and nothing is written. A non-empty clash list switches the dialog to a confirm stage listing the file names with Overwrite / Cancel; only Overwrite calls `export_to` (core). Cancel in the confirm stage returns to the form (nothing written) so the name or folder can be changed; the form's Cancel closes the dialog.
- After a successful write the folder becomes `tab.export_folder` (Open export folder opens it), the status line names the written files (`state::export_to_message`), and the dialog is hidden.
- Pure decisions unit-tested in state.rs: default folder (Export folder else Figure folder), default name, clash text and status message.
- Changed after self-review: none. Files keep CRLF line endings.

## Blockers / Challenges

None

## Commits

- 875cccf feat: Export to… dialog with formats, folder, base name and overwrite confirmation (ticket 04)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
