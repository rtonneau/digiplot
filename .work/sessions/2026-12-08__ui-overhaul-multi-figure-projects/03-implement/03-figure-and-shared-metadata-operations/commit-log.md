# Ticket 03: figure-and-shared-metadata-operations

**Status:** ✅ Done

## Local Test Result

Verification Step, run from `C:\DEV\RUST\digiplot` (full output in
`.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/t03-verification-step.txt`):

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core && cargo test
```

Result: exit 0. `cargo fmt --check` and clippy (`-D warnings`) are silent. Every `test result:` line
reads `ok`:

| Run / target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `cargo test -p digiplot-core`: unit | 294 | 0 | 0 |
| `cargo test -p digiplot-core`: `tests/literarthur_import.rs` | 1 | 0 | 1 (needs the `literarthur` binary, as before) |
| `cargo test`: `digiplot` (unit) | 111 | 0 | 0 |
| `cargo test`: `digiplot-core` (unit) | 294 | 0 | 0 |
| `cargo test`: `digiplot-core` `tests/literarthur_import.rs` | 1 | 0 | 1 |
| `cargo test`: `digiplot-mcp` (unit) | 22 | 0 | 0 |
| `cargo test`: `digiplot-mcp` `tests/mcp_stdio.rs` | 5 | 0 | 0 |

25 new core tests (269 before). The ones the Verification Step names:

- Shared metadata copy on add: `project::a_new_figure_copies_the_shared_metadata_and_keeps_its_other_fields`
  and `io::a_new_figure_copies_its_image_into_a_folder_with_a_unique_slug` (the copy through
  `ops::add_figure`).
- An edit to one Figure leaving the others unchanged:
  `project::a_figure_owns_its_copy_so_an_edit_leaves_the_others_unchanged` (also: a later Shared edit
  does not reach existing Figures).
- Apply-to-Figures matching only the old value:
  `project::applying_a_shared_field_reaches_only_the_figures_with_the_old_value` and
  `..._to_the_figures_with_no_value_and_for_enum_fields`.
- Remove-last refused: `project::the_last_figure_cannot_be_removed`, and through the History
  `ops::a_refused_or_unchanged_project_operation_leaves_the_history_alone`.
- Remove then undo before Save keeping the folder:
  `io::a_removed_figure_keeps_its_folder_until_save_and_an_undo_before_then_restores_it` (the folder
  and `figure.json` are still on disk after the remove; undo gives the same Figure back; remove plus
  Save deletes the folder, the other Figure stays).
- History reporting the changed Figure on undo and redo:
  `history::undo_and_redo_report_the_figure_each_step_changed`,
  `history::merged_steps_report_their_figure_and_never_span_two_figures`,
  `history::undoing_an_add_or_redoing_a_remove_reports_a_figure_that_is_still_there`,
  `ops::project_operations_are_each_one_undo_step_that_names_its_figure`.

Other new tests: `project::{applying..., only_the_six_shared_fields_are_shared, a_rename_sets_the_name_and_never_the_slug, a_figure_needs_a_free_slug}`,
`history::{a_refused_or_no_op_step_records_no_figure, prune_forgets_the_steps_that_lead_to_a_rejected_project}`,
`ops::a_figure_add_and_its_undo_only_change_the_model`,
`io::{a_new_figure_from_an_image_in_memory_is_written_as_png, an_image_that_is_refused_leaves_no_folder_behind, a_slug_never_takes_over_a_folder_that_a_removed_figure_still_has, after_a_save_deleted_a_folder_the_history_forgets_the_steps_that_need_it, an_add_that_was_undone_leaves_a_folder_that_the_next_save_deletes, a_save_deletes_only_folders_that_were_figures, a_figure_added_to_a_format_1_folder_is_saved_with_the_migration}`.

Gaps: no GUI or MCP wiring (not in this ticket's scope: no caller outside core and its tests uses the new
operations yet). The Slint window was not run. The ignored `literarthur_imports_the_fixture` test needs the
`literarthur` binary and was not run (ignored before too).


**Correction pass 1: re-verification.** Same Verification Step command (full output and the exit code in
`.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/t03-verification-step-pass1.txt`).
Exit 0; fmt and clippy are silent; every `test result:` line reads `ok`:

| Run / target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `cargo test -p digiplot-core`: unit | 297 | 0 | 0 |
| `cargo test -p digiplot-core`: `tests/literarthur_import.rs` | 1 | 0 | 1 (as before) |
| `cargo test`: `digiplot` (unit) | 111 | 0 | 0 |
| `cargo test`: `digiplot-core` (unit) | 297 | 0 | 0 |
| `cargo test`: `digiplot-core` `tests/literarthur_import.rs` | 1 | 0 | 1 |
| `cargo test`: `digiplot-mcp` (unit) | 22 | 0 | 0 |
| `cargo test`: `digiplot-mcp` `tests/mcp_stdio.rs` | 5 | 0 | 0 |

New tests (all in `io.rs`): `a_save_deletes_only_the_folders_its_project_file_owns` (F1: a `figures/<slug>/`
made by another writer survives `save_checked` and `save_overwriting`, as do a user's folders and files;
the ProjectFile's own removed Figures are deleted),
`a_reopened_project_file_owns_the_figures_it_read_and_a_project_file_of_a_save_none_else` (F1: ownership after
reopen; the unchecked `Project::save` owns none and deletes none),
`a_figure_added_to_a_format_1_folder_never_takes_the_slug_of_its_old_figure` (F2: open v1 `fig-3`, add `second`,
remove `fig-3`, add `fig 3.png` gives `fig-3-2`, and after Save its image is still the new one),
`a_save_that_would_list_a_figure_without_its_image_is_refused_and_writes_nothing` (F3: remove, save, undo, save
is `IoError::FigureWithoutImage` for both `save_checked` and `save_overwriting`, the folder snapshot with
mtimes is unchanged and the folder still opens as saved; removing the Figure again lets the save through).
The one old test `a_save_deletes_only_folders_that_were_figures` was replaced by the first of these.
Each fix was checked by undoing it: without the F2 filter and with an ownership-blind delete the new tests fail.
Two existing tests changed because they relied on saving a Project into a folder with no image copy:
`a_project_is_written_as_format_2` and `a_project_of_two_figures_saves_and_reopens_equal` copy the images
(`copy_images`) before their second save into another folder, and `image_name_must_be_one_of_the_fixed_names`
now edits the `image_file` in `figure.json` on disk (a save with `../evil.png` is refused earlier now).

## Review Notes

Checked against the Acceptance Criteria:

1. Project-level operations, each one undoable History step (`ops.rs`, free functions that take a
   `History`; model methods on `Project` in `project.rs`):
   - `add_figure(history, figure)` -> `Project::add_figure` (refuses a bad or taken slug, copies the Shared
     metadata); `rename_figure` (sets metadata `figure`, never the slug; blank unsets);
     `remove_figure` (`ProjectError::LastFigure` for the last one); `set_shared_field`;
     `apply_shared_field(history, field, old)` (copies the current Shared value into the Figures whose
     value text equals `old`; returns how many changed).
   - A refused operation leaves the History untouched, and one that changes nothing records no step (tested).
   - The image copy is in `io`: `ProjectFile::new_figure_from_file` / `new_figure_from_image` make
     `figures/<slug>/` (unique slug from the stem, `image` when the stem has no ASCII letter or digit) and
     return the `Figure` for `ops::add_figure`. An undo of the add never touches the disk.
2. Shared copy: `SharedMetadata::{to_metadata, field_text, set_field, copy_field_to, copy_to}` in
   `metadata.rs`, plus `SHARED_FIELDS` and `MetaField::is_shared`. A Figure copies all six fields on add
   and then owns them (tested).
3. History records the Figure per step: the undo and redo stacks hold `Step { project, figure }`. `edit_at(Some(i)|None, ..)`
   is the general entry; `edit_figure*` record `Some(i)`, `edit` / `edit_merged` record `None`. New
   `undo_step()` / `redo_step()` return a `StepReport { figure }`; `undo()` / `redo()` keep their `bool`
   (so GUI and MCP callers compile unchanged). Merged edits no longer merge across two Figures.
   The reported index is clamped to the Figures the Project has after the step (undoing an add shows
   the last Figure, not an index that is gone).
4. Removal deletes only at Save: `remove_figure` only changes the model. `Project::save` now ends by
   deleting the folders under `figures/` that no listed Figure has, but only folders whose name is a slug
   and that hold a `figure.json` or an image copy (tested against foreign folders and files). It is best
   effort and after the switch, so it adds no checkpoint (the migration step counts of earlier tests
   are unchanged).

Decisions the parent may want to look at:

- **Undo after a Save that deleted a folder.** Once Save has deleted the folder of a removed Figure,
  an undo that brought the Figure back would point at a missing image. I added `History::prune(keep)`
  (drops the nearest rejected snapshot and everything beyond it, in both stacks) and
  `ProjectFile::has_images(project)`. The caller of a Save (GUI, Headless; later tickets) must run
  `history.prune(|p| file.has_images(p))` after a successful Save. Nothing calls an add or remove outside
  core yet, so no existing caller is wrong today. Tested in
  `io::after_a_save_deleted_a_folder_the_history_forgets_the_steps_that_need_it`. If you prefer, `Save`
  could be given the History; I kept the save signatures unchanged.
- **Slug choice also checks the disk.** A new Figure's slug skips names that have a folder already
  (`create_dir` decides, so it is race-free), not only names in the model. Otherwise "remove Figure `x`,
  add another image called `x`, undo twice" would overwrite the removed Figure's image. Cost: add, undo,
  add again of the same stem gives `x-2` until a Save cleans the old folder (tested).
- **Apply compares the text** a field shows (`field_text`; `""` for an unset text field, `(unset)` for an
  unset enum), so "no value" matches "no value".
- **Reported figure on a Project-level step** is `None`; add/rename/remove report the Figure they act on.
- `lib.rs` re-exports the new items (`StepReport`, `SHARED_FIELDS`, the five operations). It is outside the
  ticket's file list but only exports.
- `metadata.rs` was CRLF in the working tree; it is LF now like the others (git normalises it, `git diff`
  shows only real changes).

No review round has happened yet; nothing was changed after review.



**Parent review round 1 (base 1844e35f6a46f2ebfe8ec2de6f699ddf7d934959):** gps-reviewer (opus, high): 1 P1 + 2 P2, all accepted; correction pass 1 sent to the implementer.
- P1 io.rs:333-357 orphan cleanup deletes Figure folders another writer created (headless + window on one folder, or Overwrite) → parent decision: delete only slugs this ProjectFile owned (listed at its last open/save, or created by its own new_figure) and no longer listed; test that a folder made by another writer survives a save (checked and overwriting).
- P2 io.rs:1163-1193 new_figure in a format-1 folder can reuse the format-1 Figure's slug, then Save overwrites the new image → also skip `format_1_figure`; test the sequence.
- P2 io.rs:746-758 Save writes a Figure with no image copy (remove, save, undo, save) → Save refuses, writing nothing, when a listed Figure has no image in its target folder; test.

**Correction pass 1 (implementer):** the three findings of the parent review, all fixed with tests (see Local Test Result).

- **F1 (P1, orphan cleanup deleted another writer's folders).** `ProjectFile` has an `owned` list of slugs: the
  Figures listed when it opened the folder (or created it), plus the folders its own `new_figure_from_*` made.
  `save_stamped` takes it and `remove_orphan_figure_folders` deletes only an owned slug the saved Project no
  longer lists (still only if it holds a `figure.json` or an image copy, and never through a link). After a save
  `owned` is the listed slugs plus any folder that could not be deleted (retried next time). The unchecked
  `Project::save` passes none, so it deletes nothing. This covers Overwrite too. `new_figure_from_file` and
  `new_figure_from_image` now take `&mut self` (they record the new folder as owned). The design choice
  that a folder made by someone else is never deleted means such a folder stays if its Figure was removed
  by that writer; that is the parent's decision as given.
- **F2 (P2, slug reuse in a format-1 folder).** `new_figure` skips a candidate equal to `format_1_figure` (the
  Figure whose files still sit in the Project folder), even when the Project no longer lists it.
- **F3 (P2, Save wrote a listed Figure with no image).** New `IoError::FigureWithoutImage(slug)`. Before any write,
  `save_stamped` checks every listed Figure: its image copy is in its folder, or it is the format-1 migration
  target and the Project folder holds the image to copy. Otherwise the save is refused and nothing is written.
  `History::prune` and `ProjectFile::has_images` are kept: they stop an undo from bringing a Figure back in the
  first place (the refusal is the safety net if a caller forgets to prune).
- Side effect to know about: a Project whose Figure has no image copy (a bare `Figure::new` with an empty
  `image_file`) can no longer be saved by `Project::save`. Every real path (create, add, open) gives a Figure an
  image; only tests built such Projects, and the two above were adjusted.


**Parent review round 2 (fresh gps-reviewer, same base):** P1 and both P2 confirmed fixed with tests; no regressions in GUI/MCP/create save paths. One optional P3 (FigureWithoutImage message wording) fixed by the parent inline. Parent re-ran the full Verification Step: exit 0, all `test result: ok` (111, 297, 1+1 ignored, 22, 5).
- Carried forward: GUI and headless Save paths must call `history.prune(|p| file.has_images(p))` after a successful Save (tickets 08, 10, 11).
- Acceptance: all criteria met, no unresolved actionable findings.

## Blockers / Challenges

None. Notes on the way:
- The first test of a migrated folder used `assert_migrated`, which checks the exact one-Figure `project.json`; for a two-Figure Project I assert the moved files and `project.v1.json` directly.
- `cargo fmt` run on the workspace changed only files of this ticket (it was clean before).


## Commits

- a1caa0b feat: core Figure and Shared metadata operations with per-Figure undo reporting (ticket 03)

## Time Spent

19m (ticket-start.js to ticket-complete.js)
