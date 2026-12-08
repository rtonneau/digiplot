# Ticket 11: mcp-multi-figure

**Status:** ✅ Done

## Local Test Result

Verification Step, run from `C:\DEV\RUST\digiplot` (full output with the exit code in
`.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket11-verify.txt`):

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Result: exit 0. fmt and clippy (`-D warnings`) silent. Every `test result:` line is `ok`:

| Target | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| `digiplot` (unit) | 179 | 0 | 0 |
| `digiplot-core` (unit) | 330 | 0 | 0 |
| `digiplot-core` `tests/literarthur_import.rs` | 1 | 0 | 1 (needs the `literarthur` binary, as before) |
| `digiplot-mcp` (unit) | 27 | 0 | 0 |
| `digiplot-mcp` `tests/mcp_stdio.rs` | 6 | 0 | 0 |

The three tests the Verification Step names:

- headless two-Figure test: `mcp_stdio::headless_works_on_two_figures_named_by_figure` (list_figures,
  add_figure, an Operation and `auto_trace` on the second Figure by slug and by index,
  export_csv/export, export_all, the ambiguity error without `figure` on eight tools, undo of an add).
- live test: `digiplot` `control::tests::a_figure_argument_acts_on_that_figure_without_changing_the_one_the_window_shows`
  (the real `Remote` against the real `dispatch` on an in-process Control port: a call with `figure`
  changes that Figure, leaves `active_figure`, is exactly one undo step; plus
  `a_change_to_a_figure_the_tab_does_not_show_is_not_followed_on_screen` for the `Change` it returns).
- control protocol: `digiplot-core` `control::tests::requests_are_one_object_with_a_request_tag` (a
  request without `figure`, written as an older client would, still parses and has no `figure`;
  `figure` is left out of the line when none).

I did not launch the digiplot window (no `LOCALAPPDATA` was needed): everything above runs the
dispatcher and the Control port in process.

## Review Notes

What changed, against each Acceptance Criterion:

1. **Optional `figure` everywhere.** Core: `FigureRef` (index or slug, untagged serde like `DatasetRef`),
   `FigureInfo`, `resolve_figure(project, figure, default)` (`ops.rs`). The MCP `Target` argument struct
   now carries `project` and `figure` (parsed with a hint), so every Operation tool, `project_state`,
   `view`, `detect_axes`, `image_colours`, `export` and the new `export_csv` and `set_shared_origin`
   take it; `undo`, `redo`, `save`, `list_figures`, `add_figure`, `export_all` take only `project`
   (`ProjectOnly`). `mcp_stdio` checks which tools list `figure` in their schema. The `Executor`
   trait gained `figure` on `state`/`apply`/`detect_axes`/`image_colours`/`export` (`ViewRequest` has it
   inside). Live default: the tab's `active_figure`. Headless default: the only Figure; with several the
   error lists them (index, slug, name) (tested on 8 tools).
   `ProjectState` also says which Figure it describes (`figure`, `figure_slug`, `figure_count`).
2. **`figure` never changes the active Figure.** `dispatch` resolves the index with `with_figure`; an image
   for a Figure the tab does not show comes from `Session::image_of` (shown, parked, else read from its
   folder) without parking or switching. An Operation on another Figure returns the new
   `Change::OtherFigure { tab }`, which `main.rs` handles by doing nothing beyond the refresh `agent()`
   already does, so the shown Figure's selection, drag and Calibration run are untouched. The live test
   asserts `active_figure == 0` after `add_figure`, an `add_dataset`, an `auto_trace` (on the other
   Figure's own blue image, not the red shown one), views, queries and exports with `figure`.
3. **New tools.** `list_figures`, `add_figure` (image, optional `name`; the Figure starts with a copy of the
   Shared metadata via `Project::add_figure`, returned as `metadata`), `export_csv` (`layout` `long`|`wpd`;
   writes `<export name>.csv` in the Figure folder, returns path and text), `export_all` (`folder`, `layout`;
   written files and `skipped` with reasons, an error when nothing could be exported),
   `set_shared_origin` (the existing `SetSharedOrigin` Operation). The shared logic is in core
   (`add_figure_from_file`, `ExportedCsv::write`, `ExportedAll::write`) so both executors use it.
4. **Live: one undoable step.** The live test counts the History's undo depth: `add_figure` +1, an
   Operation with `figure` +1; the Operation with `figure` is taken back by one `undo`, which, like Ctrl+Z,
   then shows the Figure the step changed (documented in `docs/mcp.md`).
5. **Control protocol.** `Request::{State, Apply, DetectAxes, ImageColours, Export}` and `ViewRequest` gain
   `figure: Option<FigureRef>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`; new
   requests `ListFigures`, `AddFigure`, `ExportCsv`, `ExportAll` and replies `Figures`, `FigureAdded`,
   `CsvExported`, `AllExported` (`CsvLayout` is now serde). `older_window_hint` also names the new fields
   and requests. Test: old-client lines parse; `figure` is absent from the wire when none.
6. **`docs/mcp.md`.** New Figures section (the argument, the live and headless defaults, never changing
   the shown Figure, the error, add_figure, export_all), the tool table, the protocol paragraph, the
   workflow step.
7. **Deferred wording.** `project.json`-only text corrected to the Project files (`project.json` and each
   `figure.json`): `docs/mcp.md`, the `INSTRUCTIONS`/`HEADLESS` text and tool descriptions in `tools.rs`,
   the `digiplot-mcp` header and `export_notes`, the Live `save`/undo replies in
   `crates/digiplot/src/control.rs`, the headless `save` reply, and the two tests that asserted the old
   text (`tools::tests::instructions_follow_the_mode`, the live undo message in `control.rs`).
8. **Save rules kept.** Headless still goes through `save_checked`; it now also calls
   `history.prune(|p| file.has_images(p))` after every successful save (`Session::saved`), so undoing an
   `add_figure` (which deletes the Figure folder with the save) leaves no redo to a Figure with no image
   (tested). Live `save` keeps `save_checked` + `Session::saved_as`. Neither executor calls
   `ProjectFile::own_unlisted_figure_folders` (grep).
9. **Headless images.** `Session` keeps decoded images by slug and reads a Figure's at first use; the
   cache is cleared of Figures the Project no longer has after each change, so a Figure that later takes
   a freed slug reads its own image (tested with a second `blue.png`).

Self-review changes: an `ExportedAll::write` that wrote nothing is an error naming each skipped Figure
and why (the GUI shows the same case as an error); `open_project`/`new_project` on a multi-Figure
Project answer with Figure 0 and a note (headless) rather than failing, since they cannot know which
Figure the agent wants.

Files were stored with CRLF in the working tree; I edited as LF and restored CRLF on every file I
changed (`git ls-files --eol` shows `i/lf w/crlf`, as before), so the diff has no line-ending noise.


**Parent review (base 6fe05b7d693accdd77b9937e229d60e851fdc977):** independent gps-reviewer (opus, high): no P0–P2; two P3s.
- Stale `project.json` wording in three core/control.rs doc comments: fixed by the parent inline.
- `figure` silently ignored on Project-wide tools: accepted as documented. docs/mcp.md says those tools take no `figure`, and the schemas omit it.

The parent re-ran fmt, clippy and the full cargo test: all ok (179, 330, 1+1 ignored, 27, 6). Accepted: all criteria met. Known gaps: the Slint window was not driven; a refused add_figure leaves an image copy until the next successful save.

## Blockers / Challenges

None blocking. Notes and remaining gaps:

- No Python on this machine, so the multi-line edits were done with Perl and the editor tools.
- The live window was not launched: the Live path is verified through the real dispatcher and the
  real `Remote` client over a real Control port, not through the Slint UI. The new `Change::OtherFigure`
  arm in `main.rs` is a no-op by design, so nothing in the UI code path is exercised by a test.
- In Live mode `undo` after an agent edit on a Figure the window does not show switches the window to that
  Figure (the existing `Session::follow_step` behaviour, as for the user's Ctrl+Z). This is documented,
  not changed.
- A refused headless `add_figure` (files changed on disk) leaves the new `figures/<slug>/` image copy on
  disk until the next successful save deletes it as an owned orphan; nothing lists it.
- `set_metadata`'s field `figure` (the Figure's name) and the new `figure` argument share a word; the
  tool texts and `docs/mcp.md` say so.

## Commits

- 16ee3ec feat: MCP multi-Figure support, figure argument and new tools (ticket 11)

## Time Spent

23m (ticket-start.js to ticket-complete.js)
