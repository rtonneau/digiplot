# Ticket 02: export-open-folder-buttons

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot`: fmt and clippy clean; 188 passed, 0 failed (includes the new `each_tab_keeps_its_own_export_folder_and_a_new_tab_has_none`, `open_folder_command_picks_the_opener_of_the_os`, `open_folder_refuses_a_missing_folder`). Output kept in `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/ticket02-verify.txt`. Explorer was never launched by a test. The buttons themselves were not clicked in a running window.

## Review Notes

Base commit: ff7c4626d4ea6117974a0e127d8f5ac5bcae39e7. Review rounds: 0.
- Open Figure folder: enabled with the Export group (`has-project`), opens `s.figure_folder()` (main.rs `open_figure_folder`).
- Open export folder: bound to new `has-export-folder` property (set in the UI refresh, false on the Start page); disabled until `App::export_all` writes at least one file, which then records `out` in `Tab::export_folder`.
- `Tab::export_folder: Option<PathBuf>` in tabs.rs, memory only; unit test covers separate tabs and a new tab with none.
- Failures (not a folder, spawn error) go to the status line via `self.error`, no panic. Helper `state::open_folder` plus pure `state::open_folder_command(os, folder)` (explorer / open / xdg-open) with a unit test. Explorer's exit code is deliberately not checked (it is 1 on success).

## Blockers / Challenges

None

## Commits

- 4aa7498 feat: Export panel Open Figure folder and Open export folder buttons (ticket 02)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
