# Ticket 02: menu-bar

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build`: all passed (59 app tests, 87 core tests, 1 import test passed, 1 ignored as before). Output in `.scratch/tests/2026-12-07__menu-recents-calibration-select-mode/evidence/02-verify.txt`. `target/debug/digiplot.exe` launched for 6 s without error (killed by timeout); the menus were not clicked interactively.

## Review Notes

Parent: base 56d7edc50c74b1624ac21db5177a2b3f04345437; pre-existing changes: only gps session state under .work/. Recovery passes used: 0.

Checked against the criteria by reading the code, not by clicking: MenuBar on AppWindow with File (Open image, Open Project, Open Recent, Save gated on has-project, Settings, Quit), Edit (Undo/Redo gated like before), Help (About, same popup). Open Recent uses `for` and `if` inside `Menu` (supported in Slint 1.19.1: lower_menus.rs docs and menu-shortcuts syntax test); shows a disabled "(empty)" item when empty, else up to 10 entries "name  (path)" then separator and Clear list. Recent entry: confirm_discard, then open_folder; a failed open (project or image read) calls `forget_folder` (removes and saves) before the error is shown. Quit: confirm_discard then `slint::quit_event_loop()`. Settings... sets a "Settings come in the next update." status. Toolbar keeps Undo/Redo, modes, Clear crop, Fit. Removed the `#[allow(dead_code)]` on `remove_recent`. Refactored the save-and-report into `App::save_settings`. Review rounds: 0.

Parent acceptance: independent review skipped. The change is localized UI wiring (menu + callbacks reusing existing open/save/undo/about paths); the parent read the full diff and found it matches every criterion. Implementer's verification output (evidence/02-verify.txt) is credible. Implementer model: sonnet (requested medium).

## Blockers / Challenges

None

## Commits

- 11fe917 feat(ui): File/Edit/Help menu bar with Open Recent and Quit (ticket 02)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
