# Ticket 07: project-panel-tree

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot`: exit 0, fmt and clippy silent, `test result: ok. 133 passed; 0 failed` (digiplot), including `state::tree_rows_of_one_figure_*`, `state::tree_rows_of_two_figures_*`, `state::a_figure_is_named_by_its_metadata_then_its_slug`, `state::the_status_line_names_the_figure_only_when_there_are_several`, `tabs::switching_figure_keeps_each_figures_view`, `tabs::switching_to_the_shown_figure_or_to_none_changes_nothing`, `tabs::a_figure_whose_image_is_gone_is_not_shown_and_nothing_changes`, `tabs::edits_and_exports_follow_the_active_figure`. Full `cargo test`: 133 + 304 + 1 (1 ignored, needs the `literarthur` binary) + 22 + 5 passed, 0 failed. Smoke run: the built `digiplot.exe` stayed alive for 4 s (killed by `timeout`). Output in `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket07-verify.txt`, `ticket07-cargo-test.txt`, `ticket07-smoke.txt`.

Not verified: the tree and the Figure switch on screen (no GUI session that can be captured; ticket 06 had the same limit). There is no GUI way yet to add a second Figure (ticket 08), so the click path `tree-select` -> `select_tree_row` -> `select_figure` was only compiled, not exercised; its core (`Session::set_active_figure`, `tree_rows`) is unit-tested.


**Correction pass 1: re-verification.** Same Verification Step plus the full `cargo test`, run as one chain: exit code 0 (output and the exit code in `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket07-verify-pass1.txt`). fmt and clippy silent; `digiplot` 135 passed (2 new), core 304, mcp 22 + 5, 0 failed; the same 1 ignored test as before.

## Review Notes

- Tree: `state::tree_rows(project, active_figure, active_dataset)` (pure) gives rows of kind, depth, label, Point count (Datasets only), the Figure/Dataset each stands for, and `active`. A Figure is labelled by its metadata `figure` name, else its slug (`state::figure_label`). The Project panel (Slint `TreeItem`, an indented `ListView`, 240 px) sits above the Folder and Image rows; the "will be here" hint is gone.
- Selecting: a click on a Figure row calls `App::select_figure`; a Dataset row selects its Figure, then the Dataset (`select_dataset`); the Project row does nothing.
- Per-Figure view: `Session` keeps the shown Figure's `view`, `auto_fit`, `image`, `image_colours`, `colours_for` and `axes` in its existing fields (so no other code changed) and parks those of the Figures left, keyed by slug. `Session::set_active_figure(index)` swaps them; a Figure shown for the first time is read from its folder and framed. A read error leaves everything as it was. The tab holds the index in `Session::active_figure` (as ticket 1 set up); every panel, canvas action, Export, Overlay, readout and `figure_folder` already went through `s.figure()` / `s.active_figure`, which I confirmed by grep (no `figures[0]` left outside tests).
- On a switch the selection restarts (`Selection::default` then `normalise`), the Calibration state follows the mode (a run starts in Calibrate mode when the new Figure has no Calibration, as `set_mode` does), the drag and eyedropper are dropped, and `show_active` pushes the new image and re-syncs the view.
- Tab title: already the Project name (`Tab::title`); a test shows it stays the name across Figures. The status bar has a new right-hand text, `Figure <name> (n of N)`, shown only when there are several Figures (`state::status_figure`).
- Choices to confirm: the selection and any Calibration run are not kept per Figure (they restart when you come back); the Figure name in the status line is in the status bar next to the zoom, not in the transient message text; undo/redo that adds or removes a Figure (ticket 08) will have to keep `active_figure` in range and call `set_active_figure`.
- Files touched: `ui/app.slint`, `src/main.rs`, `src/state.rs`, `src/tabs.rs` only. Nothing changed after review (no independent review run by me).


**Parent review round 1 (base a68800504725c0cc2b4d878ab87844d32c358272):** gps-reviewer (opus, high): 1 P2 + 2 P3, all accepted; correction pass 1 sent to the implementer.
- P2 main.rs:1050-1054 select_tree_row selects a Dataset in the wrong Figure when the Figure switch failed → only select the Dataset when the requested Figure is shown; test the error path.
- P3 tabs.rs:115-125 parked state keyed by slug comes back for a new Figure reusing a removed slug → validate parked entries (image_file + size) or expose forget_figure(slug) for ticket 08; fix the comment.
- P3 main.rs:3300-3304 tree-select does not commit text fields before the switch → route through a Ctx method that calls commit_fields() first, like select_tab.
- Implementer choices accepted by the parent: selection and Calibration run restart on a Figure switch; the Figure name sits in the status bar next to the zoom.


**Correction pass 1 (three review findings):**
1. P2 `select_tree_row`: `App::select_figure` now returns whether the requested Figure is the one shown (false when its image could not be read, true on a switch or when it was shown already); `select_tree_row` selects the Dataset only then, so the error stays on the status line and no Dataset of the Figure still shown is selected. Test: `tabs::a_figure_whose_image_is_gone_is_not_shown_and_nothing_changes` now also checks the new `Session::shows_figure` (false for the Figure that failed, true for the one still shown), which is the check the tree makes. The App method itself needs a window, so it is not unit-tested.
2. P3 parked state keyed by slug: parked entries are now keyed by a `FigureKey` (slug, image file name, pixel size, and length and modification time of the image copy on disk) and reused only on an equal key; the shown Figure's key is kept in the Session, so what is parked is filed under what was read, not under the Project's Figure at the old index (which an undo may have changed). Added `Session::forget_figure(slug)` for ticket 08 to call on remove or undo-add (marked `expect(dead_code)` outside tests until then, so clippy stays silent). The "stale entry is harmless" comment is replaced. Tests: `a_figure_that_takes_the_slug_of_a_removed_one_does_not_inherit_its_view` (a Figure of another image on the slug of a removed, parked one shows its own image and a fresh frame) and `forgetting_a_figure_drops_what_is_kept_for_it`. Residual: a replacement with the same image file name, size, byte length and modification time would still match; ticket 08 should call `forget_figure` anyway.
3. P3 `on_tree_select`: now goes through a new `Ctx::select_tree_row`, which calls `commit_fields()` before `update`, like `Ctx::select_tab`. Not unit-tested (needs a window); `commit_fields` has its own tests.


**Parent review round 2 (fresh gps-reviewer, same base):** no findings; all three round-1 fixes confirmed with tests. The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted.
- Carried forward to ticket 08: call Session::forget_figure on remove and undo-add, and remove its `expect(dead_code)`; keep active_figure in range after undo/redo; call history.prune after Save.
- Known gap: the GUI click path and the tree rendering have not been seen on screen.

## Blockers / Challenges

None

## Commits

- 5d31ec3 feat: Project panel tree and per-Figure view switching (ticket 07)

## Time Spent

14m (ticket-start.js to ticket-complete.js)
