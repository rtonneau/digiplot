# Ticket 08: figure-management-and-shared-metadata-ui

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (from `C:\DEV\RUST\digiplot`): exit 0. fmt and clippy (`-D warnings`) are silent. Every `test result:` line reads `ok`: `digiplot` 150 passed (was 135), `digiplot-core` 304, `tests/literarthur_import.rs` 1 passed + 1 ignored (needs the `literarthur` binary, as before), `digiplot-mcp` 22 + 5; 0 failed. Output in `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket08-verify.txt`.

The tests the Verification Step names:
- undo switching the active Figure: `tabs::undo_switches_to_the_figure_the_step_changed` (undo and redo of steps on another Figure switch to it, a step on the shown one does not), `tabs::an_undone_add_and_a_removed_figure_keep_the_active_figure_in_range`, `control::an_undo_that_changes_another_figure_or_removes_the_shown_one_moves_the_tab_to_it` (an agent's undo/redo in Live mode, `Change::FigureSwitched`);
- the apply offer listing only the Figures holding the old value: `state::the_apply_offer_lists_only_the_figures_holding_the_old_value`, `state::the_apply_offer_works_for_a_choice_field_and_names_one_figure_in_the_singular`, and through the App `tests::a_shared_change_offers_only_the_figures_holding_the_old_value` (offer `[0, 2]`, nothing applied until `apply_shared`, the Figure with its own paper untouched);
- remove disabled for the last Figure: `state::a_figure_can_be_removed_unless_it_is_the_last_one` (the button's `enabled`) and `tests::the_last_figure_cannot_be_removed_and_removing_the_shown_one_shows_another` (the operation is refused too, History untouched).

Other new tests: `tabs::{removing_a_figure_before_the_shown_one_moves_its_index_not_the_figure, a_figure_that_cannot_be_read_is_skipped_for_the_next_and_the_index_stays_in_range, a_save_makes_the_history_forget_the_steps_that_need_a_deleted_figure}`, `tests::{a_new_figure_is_selected_and_starts_with_the_shared_metadata, removing_a_figure_that_is_not_shown_keeps_the_one_shown, a_figure_is_renamed_without_moving_its_folder}`, `state::the_shared_fields_show_as_the_metadata_panel_shows_them`; `tests::commit_fields_commits_every_field_that_commits_when_it_loses_the_focus` now also checks the three Shared text fields.

Smoke run: `target\debug\digiplot.exe <v1 Project folder>` stayed alive for 6 s (killed by `timeout`, exit 124, no panic; `evidence/ticket08-smoke.txt`). The Slint file compiles (build script). The window was not driven by hand (see gaps).

**Correction pass 1: re-verification.** Same Verification Step, run as one chain with its exit code appended: `exit=0` (output in `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket08-verify-pass1.txt`). fmt, clippy (`-D warnings`) and the build script are silent. `digiplot` 152 passed (2 new), core 304, literarthur import 1 + 1 ignored, mcp 22 + 5, 0 failed. Smoke run with `LOCALAPPDATA` pointed at `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/localappdata` (the user's settings were not touched): the window stayed alive for 6 s (`evidence/ticket08-smoke-pass1.txt`).

## Review Notes

Checked against the Acceptance Criteria:

1. **Project panel buttons.** `app.slint`: "Add image…", "Add from clipboard", "Rename Figure…" (a popup with a name field, OK/Cancel/Enter) and "Remove Figure" (`enabled: has-project && can-remove-figure`, false for the last Figure). Remove asks first (native Yes/No dialog like the existing ones, naming the Figure with its Dataset and Point counts), then removes the Figure that was shown when the button was pressed (by slug, so a tab change during the question cannot remove another). Add, rename and remove go through core's `ProjectFile::new_figure_from_file` / `new_figure_from_image` + `add_figure`, `rename_figure`, `remove_figure`; a new Figure is selected (`Tab::show_figure`). Add from image… takes several files at once; "from clipboard" takes the image on the clipboard (named `pasted-<timestamp>`) or image files copied in the file manager.
2. **Project menu** (between File and Edit): Add Figure from image…, Add Figure from clipboard, Export all… (the existing Export all), disabled without a Project.
3. **Shared metadata** group in the Project panel: Paper, Source, Type, x is, x unit, y unit. A change calls `set_shared_field`; if Figures still hold the old value (`state::shared_offer`) a Yes/No dialog names them (labels) and, on Yes, `apply_shared_field` (a second undo step). No offer when no Figure holds the old value. The text fields commit with the others in `commit-fields` (focus loss, Enter) and carry the tab they were typed under.
4. **Undo/redo switching to the changed Figure.** `Tab::step_history` uses `History::undo_step`/`redo_step` and `Session::resync(report.figure)`: it shows the Figure the step changed (selection and Calibration run start afresh, as on a tree click), and the status line names it. The agent's undo/redo in Live mode does the same (`Change::FigureSwitched`, `control.rs`; one extra variant, so `control.rs` is touched although the ticket list does not name it).

Requirements carried forward:
- `Session::forget_figure` is called on remove (`App::try_remove_figure`) and, through `Session::forget_gone_figures`, after every resync, so an undone add, a redone remove or a removal by an undo is forgotten; its `cfg_attr(not(test), expect(dead_code))` is gone.
- `active_figure` is kept in range: `Session::resync` follows the Figure shown to the index it has now (a Figure before it removed or added back), shows the one the step changed (clamped by core), and falls back to the next readable Figure, and in the worst case (no image readable) only clamps the index (the image shown is then stale, with the error on the status line). `Session::set_active_figure` now compares the Figure (slug, image file, size), not the index. The same applies to `control::step`.
- After every successful GUI Save, `Session::saved_as` runs `history.prune(|p| file.has_images(p))` (also after the agent's Save in `control.rs`); tested with a removed Figure, Save, and no undo left.
- `Ctx` commits the pending text fields before Add, Rename, Remove, undo and redo (`Ctx::history_step` is new; Ctrl+Z/Y and the Edit menu go through it).
- Remove pre-shows the next Figure, so a Figure that cannot be read refuses the removal rather than leaving the tab on a gone one.

Choices to confirm: the Rename dialog edits the Figure's metadata name (same as the Metadata panel's Figure field; its folder keeps its name); the Project menu sits before Edit; "Remove Figure" removes the shown Figure only (no per-row action in the tree); the apply offer is asked after the update that set the field ends (a zero-delay timer), so it can appear just after the tab switch that committed it, and applies to the tab it was typed under.


**Parent review round 1 (base 9811f06395d225f66f20346295172dac995eb83b):** gps-reviewer (opus, high): 1 P2 + 2 P3, all accepted; correction pass 1 sent. All carried-forward requirements were confirmed in the code.
- P2 app.slint:1359-1466: the Project panel overflows at the 600 px minimum height (Shared metadata clipped) → ScrollView or a flexible tree height.
- P3 main.rs App::rename_figure: OK with an unchanged label records a silent edit → skip it when unchanged.
- P3 tabs.rs Session::resync: undoing an add clamps to the last Figure instead of keeping the shown one → keep `here` when the step's Figure no longer exists; test with three Figures.
- Process note: the implementer's smoke run wrote the user's real %LOCALAPPDATA%\digiplot\settings.json (entries removed by hand; the previous active_tab is unknown). Future runs must point LOCALAPPDATA at a scratch dir.

**Correction pass 1 (three review findings):**
1. P2 Project panel clipped at 600 px: the panel content (tree, rows, buttons, Shared metadata group) is now inside a `ScrollView` (`content-width: self.visible-width`), so every row is reachable by scrolling when the window is short. The tree keeps its 240 px. Not seen on screen (no window driven by hand); it compiles without warnings and the window starts.
2. P3 Rename with the unchanged name: `state::rename_is_noop(figure, name)` (trimmed name equals the label shown) and `App::rename_figure` returns before the History call, so OK on the prefilled label records no undo step. Tests: `state::renaming_a_figure_to_the_name_it_shows_is_no_rename`, and `tests::a_figure_is_renamed_without_moving_its_folder` now first renames to the slug and checks `can_undo()` is false and `metadata.figure` is unset.
3. P3 undo of an add clamped onto another Figure: `Session::follow_step(report, figures_before)` (used by `Tab::step_history` and `control::step`) passes the step's Figure to `resync` only when the step did not leave fewer Figures; for an add undone or a remove redone the Figure is gone, so `resync(None)` keeps the Figure shown (`here`). Test `tabs::undoing_an_add_keeps_the_figure_shown_when_it_is_still_there` (A, B, C with C added: A shown, undo gives A; B shown, undo gives B; redo of the add shows C). The test expects A where the old clamping would have shown B (reasoned from the code, the old code was not re-run). The earlier tests (undo of an add with the added Figure shown gives the first Figure; redo shows it again) still pass.


**Parent review round 2 (fresh gps-reviewer, same base):** no findings; all three round-1 fixes confirmed with tests. The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted.
- Known gap: the window has not been driven by hand. Not seen: the ScrollView at 600 px and its wheel/focus behaviour with the tree, Rename popup focus and Enter, the add/rename/remove/undo/Paper sequence with the native dialogs. These are flagged for the user's manual check.

## Blockers / Challenges

- Slint cannot reach an element inside a `PopupWindow` from outside it, so the Rename field is focused by an `init` callback of its own `LineEdit` instead of by `rename-edit.focus()` in the button.
- The window itself was not driven by hand in this environment: the add/rename/remove/undo/Paper-edit sequence the reviewer runs is covered by the App-level tests (no window needed), the dialogs and the Slint layout are not. The Project panel is now taller (tree 240 px + buttons + six Shared rows); at the minimum window height (600 px) the lower rows may be cut off, the panel has no scroll.
- Side effect to know about: the smoke run of the GUI saved my test Project into the user's real `%LOCALAPPDATA%\digiplot\settings.json` (Recent and open tabs). I removed those entries by hand; `active_tab` was set to the last remaining tab (its previous value is not known).

## Commits

- 3420961 feat: Figure management, Project menu and Shared metadata in the GUI (ticket 08)

## Time Spent

23m (ticket-start.js to ticket-complete.js)
