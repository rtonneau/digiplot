# Ticket 01: figure-project-split

**Status:** ✅ Done

## Local Test Result

Verification Step, run from `C:\DEV\RUST\digiplot` (full output in
`.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/verification-step.txt`):

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Result: exit 0. `cargo fmt --check` and clippy (`-D warnings`) silent. Every `test result:` line is `ok`:

| Target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `digiplot` (unit) | 110 | 0 | 0 |
| `digiplot-core` (unit) | 254 | 0 | 0 |
| `digiplot-core` `tests/literarthur_import.rs` | 1 | 0 | 1 (needs the `literarthur` binary, as before) |
| `digiplot-mcp` (unit) | 20 | 0 | 0 |
| `digiplot-mcp` `tests/mcp_stdio.rs` | 5 | 0 | 0 |

`crates/digiplot-core/tests/literarthur_import.rs` is not modified (`git status` does not list it) and
`fixture_is_current` passes against the unchanged `tests/fixtures/fig-1.json`.

Extra evidence (all under `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/`):

- `out-old/` vs `out-new/`: the same program (`dump-new/src/main.rs`) run against the base commit
  (`git archive HEAD` in `base/`) and against this tree. It writes three populated Projects (figure name
  set, unset, and blank), their `project.json`, Export and Overlay, and re-saves each reopened Project.
  `diff -r out-old out-new` is empty: `project.json`, the Export JSON, the Overlay PNG and every file name
  are byte-identical. `min-old.json` and `min-new.json` (a minimal Project) are identical too, and that
  text is the golden `FORMAT_1_TEXT` of the new `io` test.
- `tests-old.txt` / `tests-new.txt`: `cargo test -p digiplot-core -- --list` at the base commit and now.
  No core test was lost; 16 are new (listed below).

New tests: `export::a_format_1_project_keeps_the_file_names_of_its_old_project_name`,
`export::the_export_name_is_the_slug_of_the_metadata_figure_over_the_figure_slug`,
`export::without_a_usable_metadata_figure_the_export_name_is_the_figure_slug_then_export`,
`history::an_edit_of_one_figure_leaves_the_other_and_is_one_undo_step`,
`history::editing_a_figure_that_is_not_there_is_refused_and_changes_nothing`,
`io::a_project_of_one_figure_is_still_written_as_format_1`,
`io::a_format_1_file_opens_as_a_project_of_one_figure_named_after_the_old_project`,
`io::a_new_project_names_its_figure_after_the_image`, `io::format_1_holds_exactly_one_figure`,
`io::the_shared_metadata_is_not_part_of_format_1`,
`ops::an_operation_acts_on_the_figure_it_is_given_in_one_undo_step`,
`ops::an_operation_on_a_figure_that_is_not_there_is_refused_and_leaves_the_history_alone`,
`ops::the_state_is_that_of_the_figure_asked_for_under_the_project_name`,
`project::{a_project_holds_ordered_figures_and_never_none, the_slug_of_a_figure_follows_the_project_name_then_the_image, figure_serde_round_trip}`
(and `project_serde_round_trip` now covers the Project), plus `tabs::a_session_shows_its_active_figure_which_is_the_first_one_for_now`
in the `digiplot` crate.

Gaps: I did not run the Slint window by hand (no GUI session here); the GUI is covered by its existing
unit tests (state, tabs, control dispatch) and by `cargo build`. The ignored `literarthur_imports_the_fixture`
test needs the `literarthur` binary and was not run (it was ignored before too).

## Review Notes

Checked against the Acceptance Criteria:

1. Model: `Figure` (slug, image file and size, crop, Calibration, Datasets, Metadata) holds every method
   that `Project` had; `Project` is now name + `SharedMetadata` + `figures: Vec<Figure>` (built by
   `Project::new` / `from_figure`, so never empty), with `figure(i)` / `figure_mut(i)` and
   `ProjectError::NoSuchFigure`. `SharedMetadata` (Paper, Source, Record type, X condition, X unit, Y unit)
   lives in `project.rs`; format 1 has no place for it, so it is not written yet (documented, tested).
2. Functions: `export_wpd`, `export_name`, `save_export`, `digitise_*`, `render_overlay`, `save_overlay`,
   `render_agent_view*`, `starting_colour`, `auto_trace*` take `&Figure`. Operations take a Project and a
   Figure index: `apply(history, figure, op)`, `apply_with_image(history, figure, op, image)`,
   `History::edit_figure` / `edit_figure_merged`, `ProjectState::of(history, figure)`,
   `ProjectInfo::new(folder, history, figure)`. A missing index is `NoSuchFigure` / `OpError::Project`,
   with the History untouched (tested). The wire format of `ProjectState` / `ProjectInfo` is unchanged.
3. Export name: slug of metadata `figure`, else `Figure::slug`, else `export`. A format-1 file gets
   `Figure::slug_for(name, image_file)`: the slug of the Project name, else of the image file's stem. Tested
   against the old rule for several names.
4. Format 1: read into a one-Figure Project and written from it with the same field order. Byte identity
   with the base commit is shown above. A Project with zero or several Figures is refused on save with
   the new `IoError::FigureCount` (nothing written); format 2 is ticket 02.
5. GUI and MCP: `Session` has `active_figure` (0 for now) and `Session::figure()`; the GUI's reads, edits,
   Operations, zone stamps and Control port replies go through it. Headless uses a `FIGURE = 0` constant.
   Tests use Figure 0 (explicit `figures[0]` / `edit_figure(0, ..)`).
6. `literarthur_import.rs` is untouched and passes.

Decisions the parent may want to look at:

- **`Deref<Target = Figure>` on `Project`** (a documented one-Figure shorthand, in `project.rs`, about 15
  lines). It is the only way `literarthur_import.rs` can compile with no edit: it builds a `Project` and
  uses `p.calibration`, `p.add_dataset(..)`, `p.metadata` and passes `&project` to `export_wpd`. Nothing else uses it: I commented the two `impl`s out and ran `cargo check --workspace --all-targets`,
  and only `literarthur_import.rs` fails (12 errors). If you prefer to drop it (the Rust API guidelines
  discourage `Deref` outside smart pointers), delete the two `impl`s and, in that test, change `Project`
  to `Figure` (import, `fixture_project`, `point_count`) and `Project::new` to `Figure::new`.
- **Degenerate slug**: a format-1 name with no ASCII letter or digit (for example `图`, or an empty name in a
  hand-edited file) gets the slug `image` (the in-folder image's stem), so its Export is now `image.json`
  where it was `export.json`. This follows the ticket's "(else of the image stem)" and keeps the slug
  non-empty for ticket 02's `figures/<slug>/`. Normal names, and every name produced by `Project::create*`
  (the image stem), keep their file names. `Project::new("图")` itself gives an empty slug (no image yet),
  so its export name is still `export`.
- **Fallible `edit_figure`** (`E: From<ProjectError>`): the GUI wraps closures in a small `Refused` newtype
  and maps `CalibrationError` closures with `ProjectError::from`; no panic on a bad index anywhere in core.
- **Files outside the ticket's list that I had to touch**: `crates/digiplot-core/src/trace.rs` and
  `colours.rs` (`auto_trace*` and `starting_colour` took `&Project`, now `&Figure`) and
  `crates/digiplot-mcp/src/remote.rs` (a test stand-in calling `ProjectInfo::new` / `apply`).
- Line endings: the working tree had CRLF (git `core.autocrlf=true`, index is LF). The files I edited are
  LF now; `git diff` / `git diff --check` show only the real changes.

Nothing was changed after review; no review round has happened yet.


**Parent review (base 523052855e23ce76c0e5c9fa6afccaf10ca00795):** independent gps-reviewer (opus, xhigh), 2 P3 findings.
- F1 (project.rs slug_for: non-ASCII format-1 names export as `image.json` instead of `export.json`): accepted as is: rare edge case, disclosed, keeps Figure slugs non-empty for ticket 02's folders.
- F2 (export.rs export_name trusted `Figure::slug`): fixed by the parent inline (correction pass 1): `export_name` re-slugs the slug; test `export_name_re_slugs_a_figure_slug_read_from_a_file`.
- Re-ran the full Verification Step after the fix: exit 0, all `test result: ok`.
- Acceptance: all criteria met; format-1 output byte-identical (reviewer diffed evidence); Deref on Project kept so literarthur_import.rs stays unmodified.

## Blockers / Challenges

None. Notes on the way: Python is not installed here, so scripted edits used perl/sed; a first batch of
perl multi-line edits silently missed on CRLF files, which I caught by compiling and re-grepping each file.

## Commits

- a806f9d refactor: split the model into Project and Figure (ticket 01)

## Time Spent

33m (ticket-start.js to ticket-complete.js)
