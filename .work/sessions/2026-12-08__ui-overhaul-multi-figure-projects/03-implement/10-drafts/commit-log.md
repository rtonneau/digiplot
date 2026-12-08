# Ticket 10: drafts

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test draft && cargo test`: exit code 0. fmt and clippy silent. The 20 `draft_*` tests are listed and pass (6 in core `io`; 14 in the digiplot binary: 2 in `settings`, 9 in `tabs`, 3 App level in `main`). Every `test result:` line reads `ok` (digiplot 172, core 323, mcp 22 + 5, rest 0). Output with the exit code: `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket10-verify.txt`.

Smoke: `target/debug/digiplot.exe` started with `LOCALAPPDATA` pointed at `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/localappdata-smoke`, still running after 5 s (killed). The GUI was not driven (no click automation here), so the Draft dialog, the save dialog and the window-close flow are checked by compiling the Slint and by unit tests of the logic behind them, not by hand.

All tests use temp dirs: the App tests build `App::new(Settings, Some(<temp>/config))`, so Drafts and settings land under the temp directory, never in the real `%LOCALAPPDATA%`.

**Correction pass 1:** re-ran the same command: exit code 0, fmt and clippy silent, every `test result:` line `ok` (digiplot 176, core 325, mcp 22 + 5). 26 `draft_*` tests (8 in core `io`, 18 in the digiplot binary), 6 new. Output with the exit code: `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket10-verify-pass1.txt`. digiplot.exe started again with `LOCALAPPDATA` under the scratch folder and ran 4 s; GUI not driven. Tests use temp dirs only; the new link test makes a junction (Windows) or symlink (Unix) inside its temp dir.

**Correction pass 2:** same command: exit code 0, fmt and clippy silent, every `test result:` line `ok` (digiplot 177, core 327, mcp 22 + 5). 29 `draft_*` tests (10 in core `io`, 19 in the digiplot binary), 3 new. Output with the exit code: `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket10-verify-pass2.txt`. digiplot.exe ran 4 s with `LOCALAPPDATA` under the scratch folder; GUI not driven.

## Review Notes

Against the Acceptance Criteria:

1. Open image, paste, drop create a Draft in `<config>/drafts/<name>.digiplot`, no folder prompt (`Ctx::new_project_parent`; open image now uses `create_available`, so a taken name gets `-2`, `-3`, tested in `draft_a_name_taken_in_the_drafts_directory_gets_a_number`). If the config dir cannot be resolved it falls back to the old default-folder/ask behaviour.
2. Autosave: `refresh()` calls `App::autosave_drafts()`, so every History step (edit, undo, redo, agent edit) writes each Draft tab whose Project differs from what was written (`Tabs::drafts_to_write`); a drag in progress delays the write to its end; a saved Project is never listed. The write is `ProjectFile::autosave`: the two-writer guard applies; if it refuses, the error is shown once and the Draft is not retried until its next change (`Session::autosave_due`).
3. First Save: `Ctx::save_tab` keeps the existing guard check and overwrite question, then for a Draft opens `save_file` (name `<name>.digiplot`, starting in the default Project folder setting if it is a folder), and `Session::save_draft_as` does `ProjectFile::move_to` (rename; copy + delete when the rename fails; a taken name or a failed move changes nothing), names the Project after the folder, saves through `save_checked`/`save_overwriting`, then `saved_as` (prunes the History). The tab, the guard stamp (content based, so unchanged by the move), Recent Projects (old removed, new added) and open-tabs list follow. A target under the drafts directory is refused. Tested at core, `Session` and App level.
4. Close: a Draft tab, or the window with Draft tabs, asks Save / Keep draft / Discard / Cancel in a new Slint `draft-dialog` (a Slint popup, because rfd's three-button custom labels need the common-controls v6 manifest this exe does not have). One Draft at a time (`Ctx::ask_drafts`/`next_draft`/`draft_answer`); window close returns KeepWindowShown and ends the event loop after the last answer. Discard deletes the folder only if it is under the drafts directory (`App::remove_draft`). While quitting, Keep draft leaves the tab, so the next start reopens the Draft; closing one tab, Keep closes it and leaves it in Recent. Saved Projects keep the old Yes/No discard question; `Tabs::unsaved()` now leaves Drafts out, `Tabs::drafts()` lists them, `Tabs::close_ask` decides.
5. Recent and the Start page (same list) show `name  (Draft: <path>)` for a Draft (`tabs::recent_title`); the window title adds `(Draft)`. Reopening works from Recent and as a restored tab (tested with `restore`).

Decisions to review:
- Autosave does not delete the folders of removed Figures (new `ProjectFile::autosave`; they stay owned and the next real Save deletes them). With `save_checked` plus `saved_as` instead, removing a Figure in a Draft would have pruned the undo steps that bring it back, as soon as the autosave ran. A real Save, including the first, still calls `saved_as`.
- The first Save renames the Project (`project.name`) to the folder name through the History, so the tab title follows (one undo step, pruned or not like any other).
- Settings dialog wording for the default Project folder changed to "where Save starts"; the field keeps its name in `settings.json`.

Gaps: README.md line 25 still says Open image asks where to create the folder (not in this ticket's files). The Control port `new_project` request (agent) still creates in the folder the agent names, not a Draft. Nothing changed after review: this is the implementer's own pass, no reviewer feedback yet.


**Parent review round 1 (base 228abe2e9b912bd7a4af8f3e79364fc92695ed88):** gps-reviewer (opus, high): 3 P2 + 2 P3, all accepted; correction pass 1 sent.
- P2 main.rs:2997: Keep draft drops changes whose autosave failed → try the autosave at close; if it fails, keep the tab and offer Save or Cancel; test.
- P2 main.rs:3543/3009: Save… closes a moved-but-unsaved tab → return whether the save succeeded; keep the tab open otherwise; test.
- P2 settings.rs:241: is_under is lexical (`..` on POSIX) → refuse ParentDir; canonicalise and check for a real dir in remove_draft; test.
- P3 io.rs:1419: copy fallback deletes without a check → sync and compare the file list and lengths before deleting; test.
- P3 io.rs:1346: Figure folders kept by autosave are forgotten on reopen → at open, count unlisted figures/<slug> folders holding a figure as removable; test.

**Correction pass 1 (implementer), the five findings:**
1. P2 Keep draft: `App::write_draft(id)` writes any change not on disk (forced `Session::autosave`, even after an earlier refusal). `next_draft` calls it before asking; if it fails the dialog shows the reason and offers only Save… and Cancel (new Slint property `draft-unwritten` hides Keep draft and Discard), and the Keep branch of `draft_answer` calls it again and, on failure, keeps the tab (also while quitting) and ends the asking. Test `draft_keeping_a_draft_whose_changes_were_not_written_is_refused` (another writer changes the files, autosave refused, `write_draft` errs, tab and changes still there). The Cancel/Keep-refused branch itself is in `Ctx` and not unit-tested (needs the window).
2. P2 moved-but-unsaved: `App::save_draft` now returns true only when the Project is saved in the new folder; `Ctx::save_draft` returns that instead of "the tab is no longer a Draft", so `draft_answer` ends the asking (`closing = None`) and keeps the tab. The tab stays at the new folder, dirty, and a normal Save works from there. Test `draft_a_draft_that_moved_but_was_not_written_is_not_reported_as_saved`.
3. P2 `..`/links: `is_under` is false when either path has a `..` component (`draft_a_path_with_a_parent_component_is_under_nothing`); `App::remove_draft` additionally requires `symlink_metadata` to say real directory and the canonical folder to be strictly inside the canonical drafts directory (`is_real_draft_folder`); a folder already gone still counts as deleted. Test `draft_a_discard_deletes_nothing_that_only_reads_like_a_draft_folder`: a `drafts/x/../../a.digiplot` path and a junction `drafts/link.digiplot` to a real Project outside; both refused, Project intact.
4. P3 copy fallback: `move_folder_with` takes the copy as a parameter; after it, `verify_copy` calls `sync_all` on each copied file and compares the file and folder list with file lengths against the source; on a mismatch `to` is removed and an error returned before `from` is deleted. Test `draft_a_copy_that_lost_something_is_refused_and_the_old_folder_stays` (a copy that drops a file, one that cuts one byte, one that adds a file, then a faithful copy passes).
5. P3 reopen: `ProjectFile::open` now also owns the unlisted `figures/<slug>` real folders that hold a `figure.json` or image copy (`owned_at_open`), so the next real Save deletes them; a folder with neither is left alone. Test `draft_a_removed_figures_folder_kept_by_an_autosave_is_still_deleted_after_a_reopen`. Side effect: this applies to every Project opened, not only Drafts, so a Figure folder another writer left unlisted is removable by this window's next Save; flagging that for review.


**Parent review round 2 (fresh gps-reviewer, same base):** four of the five round-1 fixes confirmed. Two new findings caused by pass 1:
- P1 io.rs:1084/1364: `ProjectFile::open` owns unlisted figures/<slug> folders for every Project, which brings back ticket 03's P1 (another writer's folder deleted).
- P2 io.rs:1474-1481: verify_copy opens copies for write, so a read-only image makes every cross-drive first Save fail.

The correction allowance was exhausted; the user approved a second correction pass (pass 2):
- open owns only listed slugs; claiming unlisted folders becomes opt-in, for GUI Draft opens only; test that another writer's unlisted folder survives a non-Draft open plus save_checked/save_overwriting.
- Flush in copy_folder as the copy is written; verify_copy compares listings and lengths only; read-only file test.

**Correction pass 2 (implementer):**
1. P1 ownership: `ProjectFile::open` owns only the listed slugs again (ticket 03's rule). The unlisted-folder rule moved to the opt-in `ProjectFile::own_unlisted_figure_folders(&mut self)`, called only through the new `tabs::open_project(folder, drafts)`, which opts in when `is_draft(folder, drafts)`. The GUI paths use it: `Ctx::try_open_folder`, `Ctx::try_reload_tab` and `tabs::restore` (which now takes the drafts directory). `control.rs` (Live) and `headless.rs` still call `ProjectFile::open` and never opt in. Tests: core `draft_another_writers_unlisted_figure_folder_survives_a_plain_open_and_every_save` (an unlisted folder with an image exists before a plain open; `save_checked` and `save_overwriting` keep it; an opted-in open still keeps a folder made after it, and one with no Figure in it); tabs `draft_only_a_draft_owns_the_figure_folders_an_autosave_kept_after_a_reopen` (the reopen test through the Draft path via `restore`; the same shape in a non-Draft, through `open_project` and `restore`, is kept). The earlier core reopen test now calls the opt-in.
2. P2 read-only: `copy_folder` writes each file with `copy_file` (`File::create_new`, `io::copy`, `sync_all`; no attributes copied), and `verify_copy` is only the listing and length comparison. Test `draft_a_copy_of_a_folder_with_a_read_only_file_is_made_and_verified`: a read-only image in the source, cross-drive path forced; the copy succeeds, is not read-only, and the old folder is deleted (permissions restored in the test so the temp folder is cleaned).

Remaining: an opted-in Draft that an agent in Live mode adds a Figure to through the same window is unaffected (the window lists it); a second writer on a Draft folder (headless on the Draft path) could still lose a just-added unlisted folder to this window's next Save, since the window opted in at open. Draft folders live in LOCALAPPDATA, so that needs someone to point an agent at it.


**Parent review round 3 (fresh gps-reviewer, same base):** no findings; both round-2 fixes and all round-1 fixes confirmed. The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted.
- Known gaps: the GUI dialogs and the close/quit flow were not driven; the cross-drive move is only simulated.
- Not done in this ticket: README line 25 still describes the old Open image flow, and the Control-port new_project request does not create a Draft.

## Blockers / Challenges

- rfd custom button labels (Save / Keep draft / Discard) need the common-controls v6 manifest, so the three-way question is a Slint popup instead, which needed a small queue in the App for the window-close case.
- The "failed move leaves the Draft intact" test: a copy that fails half way is only reproducible with a file held open without sharing, so that test is `#[cfg(windows)]`; the other failure cases (a taken name, a blocked target, a move into itself) run everywhere.
- First clippy run flagged `cloned_ref_to_slice_refs` in two of my tests; fixed with `std::slice::from_ref`.

## Commits

- 5ceb8f2 feat: Drafts in LOCALAPPDATA, autosaved, moved at the first Save (ticket 10)

## Time Spent

50m (ticket-start.js to ticket-complete.js)
