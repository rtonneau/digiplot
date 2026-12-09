# Ticket 03: session-extract

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step as one chain (full output in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/03-verify.txt`), every command exit 0:

- `cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown`: clean.
- `cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings`: clean.
- `cargo test -p digiplot-core --no-default-features`: 380 + 7 + 1 passed, 0 failed (was 361 lib tests after ticket 02: +19 new `editor::session` tests).
- `cargo fmt --check`: clean. `cargo clippy --all-targets -- -D warnings`: clean.
- `cargo test` (all features): digiplot 101, digiplot-core 484, golden_exports 10, literarthur_import 1 (1 ignored), digiplot-mcp 28 + 6 stdio = 630 passed, 0 failed (>= 602). Ticket 02 left 611 on the same tally without `literarthur_import`'s 1 test; the comparable figure is now 629 (611 - 1 test moved from `tabs.rs` + 19 new core tests).

## Review Notes

Checked against the Acceptance Criteria:

1. New `crates/digiplot-core/src/editor/session.rs` (`pub mod session` in `editor/mod.rs`) holds `Session` (History, saved Project, `active_figure`, `View`, `auto_fit`, `image`, `image_colours`, `colours_for`, private parked Figures), the private `FigureKey` and `FigureState`, `Resynced`, and `set_active_figure`, `resync`, `follow_step`, `shows_figure`, `image_of`, `forget_figure`, `saved_as`, `is_dirty`, `project`, `figure`. New in core, split out of `Tab::step_history` / `Session::save_draft_as`: `Session::step` (undo/redo plus follow, returns `StepOutcome`) and `Session::name_project`. None of this is defined in `tabs.rs` any more (`FigureKey`, `FigureState`, `Resynced`, the Figure-switching code are gone from it).
2. No storage abstraction. The core session gets the image of a Figure it has not shown through a `FigureImages` value the host passes on each call that may need one (two `&dyn Fn`: `stamp` for the key of the image copy, `load` to decode it), and `saved_as` takes a `has_images` closure for `History::prune`. `FigureKey` keeps its stamp as an opaque `ImageStamp` (length and modification time, as before); the `std::fs::metadata` read is now the desktop's closure. Core uses no `std::fs`, builds for wasm32 without default features.
3. `tabs.rs` `Session` is a wrapper: `pub file: ProjectFile`, the private editor session and `autosave_failed`; it `Deref`/`DerefMut`s to the core session, so `s.history`, `s.view`, `s.image`, `s.saved`, `s.active_figure`... keep working as fields. Same method names and signatures as before: `new(file, project)`, `shows_figure`, `image_of`, `forget_figure`, `set_active_figure`, `resync`, `follow_step`, `saved_as`, `autosave_due`, `autosave`, `save_draft_as`, `folder`, `project`, `figure`, `figure_folder`, `is_dirty`, `is_stale` (the wrappers inject the folder closures). One addition: `Session::parts()` lends `&mut ProjectFile` and `&mut` editor session together, for calls that need both (a Deref'd field cannot be borrowed beside the direct `file` field). `Tab`, `Tabs`, Drafts, autosave, disk stamps, moves and the guard stay in `tabs.rs`; `Tab::step_history` now calls `Session::step` and keeps only the selection / Calibration-run handling.
4. Tests: every `tabs.rs` test for Drafts, autosave, the guard, Figure switching and moves is kept and passes. Edits in the test module: one test removed (`a_session_shows_its_active_figure_which_is_the_first_one_for_now`, pure session logic, moved to core under the same name), and the three helper lines `session.file.new_figure_from_file(session.history.project(), ..)` (tabs.rs `two_figures`, the slug test, `undoing_an_add...`) plus the one in `control.rs` now clone the Project first (`let current = session.project().clone();`, the idiom the Draft tests already use), because `file` is a direct field and `history` is reached through `Deref`, so the two borrows overlap. Assertions are untouched. Core gained 19 in-memory tests (no `fs`) in `editor::session::tests`: the moved test, dirty logic, Figure switching keeps each view, parked image not read again (read counter), shown/none, unreadable image, slug taken by a new Figure, `forget_figure`, `image_of`, undo/redo following Figures (`step`), crop flag of a step, removal/clamping, unreadable Figure skipped, `saved_as` prune (forgets and keeps), `name_project`.
5. `main.rs` and `control.rs`: only what the borrow checker needed under `Deref`: seven sites in main.rs bind `let active = s.active_figure;` before `&mut s.history` (same call, same values), four use `s.parts()` (`try_add_figure` and the `apply_with_image` call with the shown image in main.rs; `apply` and `add_figure` in control.rs). No behaviour change; `control.rs`'s own `step` still uses `follow_step` (it also needs the Calibration before/after, which `Session::step` does not report).

Not changed after review beyond the above; `cargo fmt` reformatted my own lines only (`git diff --stat` shows only the files below).

## Blockers / Challenges

The main design question was how to keep `s.history`, `s.view`... and `s.file` as fields of `tabs::Session` once the first group lives in core. A generic core `Session<F>` with a type alias in the desktop would have kept every borrow, but needs an extension trait for the desktop methods (an inherent impl on a foreign type is not allowed) and anticipates the Storage abstraction of ticket 04. A `Deref` wrapper kept the ticket's shape (core session without a file, desktop adds the folder) at the cost of a few edits where `&mut s.history` met another field in one expression (listed above). Ticket 04 can still make the core session generic over its storage; `FigureImages` and the `has_images` closure are what it would replace.

## Commits

- 7bfe6fc refactor(core): extract the Tab/Session model into digiplot_core::editor::session (ticket 03)

## Time Spent

20m (ticket-start.js to ticket-complete.js)
