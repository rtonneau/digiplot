# Ticket 02: project-format-2-and-migration

**Status:** ✅ Done

## Local Test Result

Verification Step, run from `C:\DEV\RUST\digiplot` (full output in
`.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/t02-verification-step.txt`):

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core io && cargo test
```

Result: exit 0. `cargo fmt --check` and clippy (`-D warnings`) are silent. Every `test result:` line
reads `ok`:

| Run / target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `cargo test -p digiplot-core io`: core unit tests matching `io` | 103 | 0 | 0 |
| `cargo test`: `digiplot` (unit) | 111 | 0 | 0 |
| `cargo test`: `digiplot-core` (unit) | 266 | 0 | 0 |
| `cargo test`: `digiplot-core` `tests/literarthur_import.rs` | 1 | 0 | 1 (needs the `literarthur` binary, as before) |
| `cargo test`: `digiplot-mcp` (unit) | 21 | 0 | 0 |
| `cargo test`: `digiplot-mcp` `tests/mcp_stdio.rs` | 5 | 0 | 0 |

The `io` tests the Verification Step names (all in `crates/digiplot-core/src/io.rs`):

- v1 open without a write: `opening_a_format_1_folder_writes_nothing` (bytes and modification time of
  every file and folder compared before and after `Project::open`, `ProjectFile::open`,
  `changed_on_disk` and loading the image).
- v1→v2 migration with `project.v1.json`: `the_next_save_migrates_a_format_1_folder_and_keeps_project_v1_json`
  and `an_unchecked_save_migrates_too`. They check the exact `project.json` (golden), `figure.json`,
  `project.v1.json` = the old bytes, and the image and 4 Exports moved with their bytes (including
  one under an earlier figure name, and a `figure.json` Export renamed `figure-export.json`). They
  also check that `notes.txt`, `My notes.json` and an `extra/` folder stay where they were.
- Mid-migration failure that still reopens: `a_failure_at_any_step_of_a_migration_leaves_a_folder_that_opens`.
  A test checkpoint stops the save before each of its 9 file steps in turn. After each stop the folder
  reopens with the same Project: as format 1 before the switch, as format 2 after it. A retry through
  the same `ProjectFile` is not refused and completes the migration. A second test does the same with
  a real file error: `a_file_error_mid_migration_leaves_a_format_1_folder_and_a_retry_completes_it`
  (an Export's destination is a non-empty folder).
- v2 round trip with two Figures: `a_project_of_two_figures_saves_and_reopens_equal` (Figures out of
  name order, Shared metadata, calibration, crop, a JPEG; `project.json` lists the slugs in order;
  saving again gives the same bytes).
- Changed-on-disk detection for a `figure.json`: `a_change_to_any_figure_json_is_noticed_by_the_guard`
  (a same-length edit of the second Figure's file, then a deleted `figure.json`), and
  `a_failed_save_is_retried_without_a_refusal_and_a_foreign_change_stays_noticed`.
- Byte-identical Export after migration: `a_migrated_format_1_project_exports_the_same_bytes_under_the_same_name`.

Other new tests: `a_project_is_written_as_format_2` (golden `project.json`; `figure.json` = the old
format-1 golden minus `format_version` and `name`), `a_format_2_folder_with_bad_figures_is_refused`,
`a_project_without_figures_or_with_an_unusable_slug_is_not_saved`, `the_shared_metadata_is_saved_in_project_json`,
`export::an_export_never_takes_the_name_of_a_project_file`. The Headless test the ticket Notes ask
for is `headless::a_format_1_folder_opened_headless_is_migrated_at_its_first_change`. Opening, a view
and a refused export write nothing there; the first change migrates the folder; later changes, undo
and redo work, and the Export lands in `figures/old/`. The GUI test is
`tabs::a_format_1_project_shows_its_image_and_exports_into_its_figure_folder_once_saved`. Three
format-1-only io tests were replaced by their format-2 versions. No other core test was lost
(`evidence/t02-core-tests-now.txt` against ticket 01's `tests-new.txt`).

Extra evidence, a cross-build check (`evidence/t02-cross-build.txt`, 60 checks, 0 failed). `t02-old/`
is built against `git archive b002ddb` (the base, which writes format 1). It wrote 4 format-1
Projects with their Exports and Overlays: an earlier export name, a JPEG, and a Project named
`figure`. `t02-new/` is built against this tree. For each Project it opens a copy (no file changed,
mtimes included), migrates it with `save_checked`, reopens it and exports again. The new Export
and Overlay in `figures/<slug>/` are byte-identical to the base build's. Both harnesses use the
repo's `Cargo.lock`.

Gaps: I did not run the Slint window by hand (no GUI session here). The GUI paths are covered by
`cargo build`, the existing GUI tests and the new `tabs` test. The ignored
`literarthur_imports_the_fixture` test needs the `literarthur` binary and was not run (it was ignored
before too).

**Correction pass 1: re-verification.** I ran the same Verification Step command again (full output
in `evidence/t02-verification-step-pass1.txt`). Exit 0; fmt and clippy are silent; every
`test result:` line reads `ok`:

| Run / target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `cargo test -p digiplot-core io` | 106 | 0 | 0 |
| `digiplot` (unit) | 111 | 0 | 0 |
| `digiplot-core` (unit) | 269 | 0 | 0 |
| `digiplot-core` `tests/literarthur_import.rs` | 1 | 0 | 1 (as before) |
| `digiplot-mcp` (unit) | 22 | 0 | 0 |
| `digiplot-mcp` `tests/mcp_stdio.rs` | 5 | 0 | 0 |

New tests:
- F1: `io::an_old_figure_json_export_never_replaces_a_newer_figure_export_json`. It covers both
  files in the Project folder, and the newer one already in the Figure folder from an earlier
  failed save.
- F2: `headless::a_save_that_fails_half_way_is_put_back_so_memory_and_disk_agree`. A folder named
  `project.json.tmp` makes the save write `figure.json` and then fail. The test checks the message,
  that memory and `figure.json` both hold the version from before, and that the next change is
  saved once the block is gone. It also checks the message of a save that fails before writing
  anything.
- F3: `io::an_overwrite_migrates_the_figure_its_project_file_opened_whatever_the_name_on_disk`
  covers a hand-edited name followed by Overwrite: the folder opens as format 2, with its image
  and Exports.
- F3: `io::a_migration_that_would_leave_a_figure_without_its_image_is_refused` covers an unchecked
  save against a hand-edited name: it is refused and nothing is written (snapshot with mtimes).
  When the Figure already has its image, the same save goes through.

Each new test fails on the code before this pass: the old Export overwrote the new one, the
Headless message had no "put back" and the disk held the undone change, and the migration wrote
a format-2 folder without the image. The cross-build check was re-run after the migration change:
`evidence/t02-cross-build-pass1.txt`, 60 checks, 0 failed.

The one path not tested is where putting the files back also fails, so the message says the
folder may hold part of the change. A persistent block makes the put-back write the differing
`figure.json` first and succeed in what matters (`holds` is then true), so I found no
deterministic way to reach that path.

## Review Notes

Checked against the Acceptance Criteria:

1. Format 2 on disk (`io.rs`, `FORMAT_VERSION` = 2):
   - `project.json` holds `format_version: 2`, `name`, `shared` (the `SharedMetadata`) and
     `figures: [{"slug": ...}]` in Project order.
   - Each Figure is in `figures/<slug>/` with its `figure.json` (`image_file`, size, `crop`,
     `calibration`, `datasets`, `metadata`, in the format-1 field order), its image copy and its
     Exports. The slug is not stored in `figure.json`: the folder name and the list are the truth.
   - New Projects (`create*`) are written as format 2 directly.
   - Every file is written temp-then-rename.
   - Save refuses, writing nothing: no Figure (`FigureCount(0)`, which no longer refuses several
     Figures), a slug that is not a slug (`BadFigureSlug`), or a duplicate slug
     (`DuplicateFigureSlug`).
   - Open checks every listed slug before it is used as a path (`../x` is refused). It also refuses
     a missing or invalid `figure.json` (`MissingFigureFile`, `BadFigureFile`), and still checks the
     image name and that the image exists.
2. Format 1 opens as one Figure and never writes: the v1 reader is unchanged. `ProjectFile`
   remembers that the folder is still format 1 (`format()`, `figure_folder()`).
3. Migration at the next save (`Project::save`, documented step by step there). It runs for the
   checked and the unchecked save alike, and the order keeps the folder openable:
   1. each `figure.json` is written;
   2. the image is copied (not moved) into `figures/<slug>/`;
   3. the root Exports (`<slug>.json`, `<slug>.overlay.png`, never `project.json`) are moved;
   4. the v1 bytes are written to `project.v1.json`;
   5. `project.json` is replaced atomically: the switch;
   6. the root image is removed.

   Step 6 is best effort, because the save is already done. The plan said "rename `project.json`
   to `project.v1.json`". I copy it instead and replace `project.json` atomically, because a rename
   leaves a moment with no `project.json` (the folder would not open). The image is copied, not
   moved, for the same reason. Moving it before the switch breaks the v1 folder.
4. Failure mid-migration: before the switch the folder is still a valid format 1. After it, a valid
   format 2. Tested at every step and with a real I/O error.
5. Two Figures round trip: tested.
6. Two-writer guard: `ProjectStamp` now hashes `project.json` plus, for format 2, each listed
   `figure.json` (by slug; an absent one counts). `ProjectStamp::read` follows the list in
   `project.json`, so it needs no state.
7. Byte-identical Export after migration: tested in core and across builds (above).
8. `docs/literarthur-interface.md`: new section "Where digiplot writes the Export". It covers the
   folder tree, the per-Figure Export (unchanged and byte-identical, new path only), that
   LiterArthur never reads `project.json` or `figure.json`, the migration, and the reserved names.

Callers: Exports and Overlays go to the Figure folder.
- GUI: `Session::figure_folder()` in `tabs.rs`, used by `main.rs` (Export, Overlay, the digitise line
  and the "Writes ... into figures/<slug> in the Project folder." hint) and `control.rs`.
- Headless: `ProjectFile::figure_folder` in `headless.rs`.
- Images load from the Figure folder in `Session::new` and in headless `load`.

Decisions the parent may want to look at:

- **Reserved Export names** (`export.rs`, `unreserved`): an Export named `figure` would overwrite
  the Figure's `figure.json` in the same folder, and one named `project` overwrites a format-1
  `project.json` (a data-loss bug that already existed). Such names get `-export` added:
  `figure-export.json`, `figure-export.overlay.png`.
  - Only these exact names change. Any image called `figure.png` gives the slug `figure`, so this
    is not rare.
  - The migration renames a root `figure.json` / `figure.overlay.png` the same way, so the moved file
    matches what a new export writes. The bytes are unchanged; the cross-build check covers a
    Project named `figure`.
  - The alternative is a `figure.json` name that no slug can take, but the ticket and ADR 0008
    name `figure.json`.
- **Failed save and the stamp** (`ProjectFile::save_overwriting_with`): in format 2 a save writes
  several files, so a save that fails part way may have written a `figure.json`.
  - If the failed save changed the files on disk, the stamp follows them, so a retry is not refused
    as another writer's change (tested).
  - If it changed nothing (a validation error, or a failure before the first write), the stamp is
    kept, so a foreign change stays noticed (tested).
- **What counts as an Export to move**: root files named `<slug>.json` / `<slug>.overlay.png` (the
  only names `export_name` produces), so Exports under an older figure name move too. Other files
  stay, for example `notes.txt`, a `My notes.json` that is not a slug, or folders.
- **Leftovers are not cleaned up**: if the last step fails, the root image stays; a later save does
  not retry removing it. A Figure folder left by a failed attempt is overwritten by the retry.
  Folders of Figures no longer listed are not deleted (ticket 3 territory).
- **Messages**: the guard texts in `IoError::ChangedOnDisk`, Headless `refusal`/notes, the GUI
  Control port replies and the GUI save/overwrite dialog now say "the Project files (project.json
  or a figure.json)". Tests check only "changed on disk", "Live mode", "overwrite", "reloaded" and
  "already open", which are kept.
- **Files outside the ticket's list that I had to touch**:
  - `crates/digiplot/src/tabs.rs`: `Session::new` loads the image from the Figure folder;
    `Session::figure_folder`; one test.
  - `crates/digiplot-core/src/overlay.rs` and `src/control.rs`: doc comments, plus their tests,
    which now pass the Figure folder.
  - `crates/digiplot-core/src/lib.rs`: a doc line.
  - `crates/digiplot-mcp/tests/mcp_stdio.rs`: it read datasets and metadata from `project.json`,
    and now reads `figures/fig2/figure.json`; it expects the Export in the Figure folder.
- **Left for ticket 11** (it owns them): `docs/mcp.md` lines 139 and 200 still say metric,
  tolerance and zones are saved "in project.json per dataset" (now `figure.json`). The tool
  descriptions in `crates/digiplot-mcp/src/tools.rs` still say changes are "saved to project.json
  at once". `mcp_stdio.rs` asserts that phrase, so I did not change it here.
- Line endings: the edited files are LF, as in ticket 01. `git diff --check` is clean.

No review round has happened yet; nothing was changed after review.


**Parent review round 1 (base b002ddb8f27041c37e0c52ba4b1f926ddddb58b8):** gps-reviewer (opus, xhigh): 3 P3 findings, all accepted; correction pass 1 sent to the implementer.
- F1 io.rs format_1_exports: an old root `figure.json` Export is moved over a fresh `figure-export.json` at migration → skip/delete the old-build file when the target exists; test with both present.
- F2 headless.rs save_or_roll_back: a partial multi-file save leaves disk ahead of the rolled-back memory and says "nothing was changed" → keep memory consistent with disk (or re-save `before`), correct message; Headless test with a mid-save failure.
- F3 io.rs migration: v1 name hand-edited on disk + Overwrite leaves a v2 folder that cannot open → refuse before writing when no Figure matches (or copy the image); test.
- `-export` reserved-name rule: accepted (prevents overwriting figure.json/project.json; bytes unchanged). docs/mcp.md + tools.rs wording deferred to ticket 11.

**Correction pass 1 (implementer):** all three findings fixed, with tests (see Local Test Result).

- **F1** (`io.rs` `format_1_exports`): the function now takes the target Figure folder. An old-build
  file that would be renamed (`figure.json` → `figure-export.json`, `figure.overlay.png` →
  `figure-export.overlay.png`) is not moved if its new name already exists, either in the Project
  folder or in the Figure folder (moved there by an earlier failed save). That file is newer.
  - I skip the old file rather than delete it, so nothing is lost. It stays in the Project folder,
    which format 2 never reads.
  - Files moved under their own name still replace one of the same name in the Figure folder:
    the Project folder's copy is the more recent one.
- **F3** (`io.rs` migration):
  - `ProjectFile` now passes the slug of the Figure it opened as format 1, and the save tries it
    before the slug the `project.json` on disk gives. So a hand-edited name followed by Overwrite
    still moves the image and Exports to the right Figure.
  - When no Figure has either slug, the migration leaves the format-1 files where they are, but
    only if every Figure already has its image in its folder.
  - Otherwise the save is refused before anything is written, with the new
    `IoError::UnmatchedFormat1Figure(slug)`. Its message names the slug, says nothing was saved
    and says to reopen. Only the unchecked `Project::save` can reach this now.
- **F2** (`headless.rs` `save_or_roll_back`):
  - If a failed save left the stamp unchanged (a refusal, or nothing written), the change is undone
    in memory as before. The message is truthful: "could not save the Project files, nothing was
    changed: ...", or the changed-on-disk refusal.
  - If the stamp moved (part of the files was written), the change is undone in memory and the
    version from before is saved over the partial files. The new `ProjectFile::holds(project)`
    checks whether the disk holds exactly that version.
  - When it does, the message says the files were put back and nothing was changed. When it does
    not, the message says the folder may hold part of the undone change, and that the next change
    or save writes the server's version over it.
  - The generic error of the `save` tool no longer claims "nothing was changed".
  - The GUI is not changed: a failed save keeps the tab's changes unsaved (dirty) and the stamp
    follows the disk, so its next Save writes everything.


**Parent review round 2 (re-review, fresh gps-reviewer, same base):** F1, F2, F3 confirmed fixed with tests. One new P3: Overwrite of a format-1 tab after `project.json` was deleted or made unreadable on disk writes a format-2 folder without its image (io.rs:703-708). Correction allowance exhausted; asked the user, who decided to skip it ("No conversion will be ever done"): recorded as won't-fix, not a blocker.
- Parent re-ran the full Verification Step: exit 0, fmt/clippy silent, all `test result: ok` (111, 269, 1+1 ignored, 22, 5).
- Acceptance: all criteria met; remaining finding waived by the user.

## Blockers / Challenges

None. Notes on the way:
- Perl one-liners with backticks and braces in Rust string literals failed to parse twice, so I
  made those edits with the editor.
- The base-commit archive's root `Cargo.toml` lists workspace members that the archive does not
  hold. Only the scratch copy (`t02-base/`) was trimmed to `crates/digiplot-core`.

## Commits

- 5d85cbb feat: Project format 2 with one folder per Figure, v1 migrated on the next Save (ticket 02)

## Time Spent

1h 32m (ticket-start.js to ticket-complete.js)
