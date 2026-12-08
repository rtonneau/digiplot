# Ticket 07: live-mode-by-project

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check; cargo clippy --all-targets -- -D warnings; cargo test` (run from the
repository root, full output in `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/07-verify.txt`).

- `cargo fmt --check`: exit 0
- `cargo clippy --all-targets -- -D warnings`: exit 0
- `cargo test`: exit 0. digiplot 105 passed; digiplot-core 223 passed, `literarthur_import` 1 passed
  and 1 ignored (needs the literarthur binary); digiplot-mcp unit tests 19 passed and
  `mcp_stdio` 5 passed; doc-tests 0.

New tests: GUI-side dispatcher (`crates/digiplot/src/control.rs`): `list_tabs_gives_folder_name_active_and_dirty_and_skips_the_start_page`,
`a_request_on_a_background_tab_edits_its_history_without_switching_tabs`,
`a_calibration_edit_of_a_background_tab_waits_for_the_tab_to_be_shown`,
`an_unknown_project_is_an_error_that_lists_the_open_tabs_and_changes_nothing`, a `project` section
in the Remote-over-port test, and the existing `requests_act_on_the_active_tab...` test is the
no-Project fallback. Core: wire round trips and `project` left out when none, `list_tabs` through
`Remote`, `unknown_project` text. MCP: stand-in window and Headless tests, `mcp_stdio` checks the
`project` property on every tool schema, `list_tabs`, and that no tool description has a
whitespace run.

Correction pass 1 (re-run after the two review findings): same command, output saved over the
same evidence file; fmt exit 0, clippy exit 0, test exit 0 with the counts above (one new test in
`tabs.rs`, one in the core `control.rs`).

## Review Notes

Base commit: adf221680667f86100e636ddc804d644ff748530.

Acceptance Criteria:
- Control protocol: `Request::ListTabs` answered by `Reply::Tabs(Vec<TabInfo>)` (`folder`, `name`,
  `active`, `dirty`; the Start page is not listed). The optional Project folder is `project` on
  every request that acts on a Project (`state`, `apply`, `view` (in `ViewRequest`), `detect_axes`,
  `image_colours`, `undo`, `redo`, `save`, `export`), placed next to `op` for Apply rather than
  inside each `Operation`. None means the active tab. `hello` and `PROTOCOL = 1` are unchanged; the
  field is `#[serde(default, skip_serializing_if = "Option::is_none")]`, so a client that never
  sends it produces the same lines as before and a new client talking to an old window sends
  nothing the old window rejects unless it names a project (tests assert the wire lines).
- Background tabs: `dispatch` resolves the tab by folder (`Tabs::find`, same folder rules as Open)
  and runs on that tab's Session without `activate`. `Change::Edited` now carries the tab id;
  `after_agent` fixes that tab's selection, drag and Calibration run, and only frames the view and
  forces the Calibration fields when it is the shown tab (`show_active` does both when the user
  shows it). The status line says "in the background tab <name>" and that Ctrl+Z works once it is
  shown. `Tabs::get_mut` lost its `#[cfg(test)]`.
- Unknown Project: the error (`digiplot_core::control::unknown_project`) names the folder and lists
  the open tabs with active and unsaved marks, and points to open_project.
- `digiplot-mcp`: new `list_tabs` tool; every tool except new_project/open_project/list_tabs takes
  an optional `project` through a flattened `Target` struct; `Executor` methods take
  `project: Option<&Path>`. Headless supports it too (its opened Projects act as the tabs,
  `dirty` never set), so the parameter means the same in both modes. Instructions, tool
  descriptions, `docs/mcp.md` (Live mode, protocol note, tool table, workflow) and `mcp_stdio.rs`
  updated; the interim open_project wording now says it makes the tab active.

Carried-over P3s: `after_agent` sets `focus_canvas` for Switched and Loaded; the stale slint comment
above `commit-fields` is gone; the `focus_canvas` doc in `App` says `refresh` applies it after `push`.

Correction pass 1: P3-1, an agent Crop change on a background tab now calls the new
`Tabs::frame_when_shown(id)` (sets `auto_fit` on that tab's session) from `after_agent`, so
`show_active`/`sync_view` frames the tab when the user shows it even after they zoomed or panned
it; the comment is corrected; test `a_background_tab_whose_crop_changed_is_framed_again_when_shown`.
P3-2, `Remote::call` passes an Error reply that starts with "not a digiplot control request" and
mentions `list_tabs` or `project` through `older_window_hint`, which appends that the window is
probably older than this digiplot-mcp and should be restarted from the same build; other messages
are untouched; test `an_older_window_refusing_list_tabs_or_project_is_named_as_older`.

Not done / for review: the Remote client methods now take the project argument first
(`state`, `apply`, `detect_axes`, `image_colours`, `undo`, `redo`, `save`, `export`), so any outside
caller of `Remote` changes; no other crate in this workspace uses it. `cargo fmt` was run on the
workspace and touched only the files listed.

## Blockers / Challenges

None. (Serde `flatten` for the shared `project` property was checked against the tool schemas in
`mcp_stdio`; it works with rmcp's schema generation.)

## Commits

- e6b90f2 feat: Live mode addressed by Project, list_tabs (ticket 07)

## Time Spent

21m (ticket-start.js to ticket-complete.js)
