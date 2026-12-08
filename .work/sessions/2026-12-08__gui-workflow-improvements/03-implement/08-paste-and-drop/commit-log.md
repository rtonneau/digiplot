# Ticket 08: paste-and-drop

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (run as three steps, full output in `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/08-verification.txt`).

- `cargo fmt --check`: exit 0
- `cargo clippy --all-targets -- -D warnings`: exit 0 (first run flagged `chunks_exact(4)` in `rgba_from_clipboard`; fixed with `as_chunks`)
- `cargo test`: exit 0. digiplot 107 passed, digiplot-core 230 passed (+1 doc-test ignored as before), digiplot-mcp 19 + 5 passed.
- New tests: `io::tests` (pasted-name from a UTC timestamp incl. leap days; Project created from an image buffer: `image.png` is a PNG holding the exact pixels, `project.json` reopens equal; two pastes in one second get `-2`, `-3`; a failed paste leaves no folder; `ProjectFile::create_pasted` stamp; classification of dropped paths: PNG/JPEG any case, other files, `.digiplot` folders any case, a folder holding `project.json`, `project.json` standing for its folder, a folder named `x.png`, a missing path), `main::tests` (clipboard bytes to image, size mismatch, alpha-less clipboard made opaque), `state::tests::shortcuts` (Ctrl+V).
- Real-window smoke test against the debug build (`08-smoke.py`, output `evidence/08-smoke.txt`, screenshots `08-*.png`; Settings redirected to a scratch dir): Ctrl+V with text on the clipboard makes no Project; Ctrl+V with an image on the Start page creates `pasted-<UTC timestamp>.digiplot/` (`image.png` starts with the PNG signature) in the default folder and fills that tab; a second paste adds a tab; a real OLE drag (a PowerShell WinForms drag source moved with real mouse input) of two images plus a `.txt` onto a Project tab opens two new tabs; on an empty tab (Ctrl+T) the first dropped image fills it (the "New tab" tab is gone in `08-e-empty-tab-filled.png`) and the second adds a tab; dropping an open Project's folder, or its `project.json`, switches to its tab with no new tab; a clean open Project whose `project.json` was changed on disk is reloaded when dropped (the new Dataset shows); an unopened `.digiplot` folder opens in a new tab.

**Correction pass 1** (re-run after the five review findings; full output in `evidence/08-verification-pass1.txt`):
- `cargo fmt --check`: exit 0; `cargo clippy --all-targets -- -D warnings`: exit 0; `cargo test`: exit 0 (digiplot 109 passed, digiplot-core 232, digiplot-mcp 19 + 5; the first-pass numbers above are 107 and 230).
- New tests: `io::tests::an_image_of_a_taken_name_gets_a_numbered_project`, `a_taken_folder_is_never_removed_by_a_failed_create` (a pre-existing folder and its files survive `FolderExists`, also when all `-2`..`-99` are taken); `main::tests::an_import_reports_its_failures_once`, `a_failure_reads_as_one_sentence`.
- Real-window smoke re-run on the rebuilt debug exe (`evidence/08-smoke.txt`, cases A-H unchanged and passing, plus new I and J): dropping `drop-a.png` a second time makes `drop-a-2.digiplot` in a new tab (8 tabs from 7); with an Explorer-style file list on the clipboard (`SetFileDropList`), Ctrl+V creates `copied.digiplot` in a new tab (8 to 9), screenshot `08-j-after-file-paste.png`.

## Review Notes

Base commit: 721774e7b3dbac5eb42796b9e71cc16cd12532ab. Changes are unstaged and uncommitted.

**Spike result (AC 1).** Slint 1.19.1 (winit backend, Windows):
- Drops: Slint has `DragArea`/`DropArea` and `DataTransfer` with file paths, but the winit backend only uses them for drags inside the app. `i-slint-backend-winit-1.19.1` never handles winit's `HoveredFile`/`DroppedFile` events (its window-event match ends in `_ => {}`), so a file dragged from Explorer reaches nothing in Slint. winit 0.30.13 itself registers the OLE drop target on Windows by default and emits `DroppedFile` per file. Slint exposes those through its own `unstable-winit-030` feature (`WinitWindowAccessor::on_winit_window_event`), so no platform crate is needed: the feature is enabled on `slint` and the hook is in `accept_drops` (main.rs). The feature is marked unstable by Slint ("may be removed or changed in future minor releases"); it is the only API that reaches the drop, and a Slint upgrade that handles drops natively would replace it.
- Clipboard images: Slint's clipboard API (`Platform::clipboard_text`) is text only, so `arboard` 3 (`image-data` feature) reads the image. It was already in the lockfile as a Slint backend dependency; `Cargo.lock` now also gains `fax` and `tiff` (arboard's image decoding). The clipboard is read on Ctrl+V or the Paste button only.
- Both were confirmed on the real window (see Local Test Result), not only from the source.

**Acceptance Criteria.**
- AC 2: Ctrl+V (canvas and Start page `canvas-key`, new `Command::Paste`) and the Start page's Paste button (now enabled, `paste-image` connected) call `Ctx::paste_image`: clipboard image, then `project_parent` (the default Project folder, else the folder dialog as Open image does; refactored out of `open_image`, which now uses it), then `ProjectFile::create_pasted` writing `pasted-<timestamp>.digiplot/` with `image.png` and `project.json`. An empty or text-only clipboard gives an error message and creates nothing.
- AC 3: `classify_dropped` (core, `io.rs`) sorts each dropped path into Image / Project / Unsupported; `Ctx::import` creates a Project per image (`ProjectFile::create`, as Open image), opens a Project folder or a `project.json` through `open_folder`, which is ticket 06's rule (an open Project switches to its tab, a clean one changed on disk is reloaded). Unsupported paths are listed in one error message after the rest was handled. The folder is asked for at most once per drop; cancelling skips the images of that drop.
- AC 4: every opened Project goes through `place_session`, i.e. `Tabs::open`: it fills an empty active tab (Start page), else adds a tab. A multi-file drop on an empty Start page therefore fills it with the first and adds tabs for the rest. A drop is accepted anywhere on the window, not only on the zone; the zone lights up ("Release to open") while files are held over the window (`drop-hover`).

**Choices to note.**
- The timestamp is UTC (`pasted-YYYYMMDD-HHMMSS`): std has no local time and I did not add a date crate for a name. Two pastes within one second get `-2`, `-3`.
- winit reports a multi-file drop one file at a time; they are gathered for 60 ms (`DROP_BATCH_DELAY`) and imported in drop order as one batch.
- A clipboard image whose pixels are all fully transparent (a source that left the alpha unset) is made opaque, since a figure is not meant to be invisible.
- The Start page text no longer says "(not available yet)"; `paste-enabled` and `drop-enabled` properties are gone.
- The pasted-image Project reuses `Project::create_folder` shared with `Project::create` (refactored, behaviour and error cases unchanged; the existing tests pass).

**Changed after review of my own diff:** clippy's `chunks_exact_to_as_chunks` in `rgba_from_clipboard`.

Not done / for the parent: nothing in `docs/` or the glossary needed a change (the glossary's Start page entry already names the drop zone and Paste). The Control port and the MCP server are untouched.

**Correction pass 1 (review round 1, five items):**
1. P2, failures hidden by later results: `Ctx::import` now collects, per item, what could not be opened (`Failed`: what was tried and the reason) and reports once after the loop through `import_summary`: "2 opened; not opened: a.png (reason); notes.txt (not a PNG or JPEG image, nor a Project folder)." With no failure, one opened Project keeps its own "Opened/Created ..." message, several give "N opened.". To collect them, `open_folder`, `load` and `reload_tab` were split into `try_open_folder`, `try_load` and `try_reload_tab` returning `Result<(), Failed>`; the old names remain as wrappers that put the failure on the status line, so Open Project, Open Recent, Open image, start-up and Paste behave as before (the `forget_folder` side effect is kept). A cancelled folder dialog still skips the images of the drop silently.
2. P3, check-then-act: `Project::create_folder` makes the parent (`create_dir_all`) and then the folder with one `fs::create_dir`, mapping `AlreadyExists` to `IoError::FolderExists`; a folder it did not create is never removed. `create_pasted` and the new numbered create share `first_free_name`, which retries the next suffix on `FolderExists` only (other errors stop at once; up to `-99`). This covers Open image too (its `Project::create` still refuses an existing folder, now atomically).
3. P3, taken name: new `Project::create_available` / `ProjectFile::create_available` (core): `<stem>`, `<stem>-2`, `<stem>-3`... The Project is named after the folder (`fig-2`). Used for dropped images and for image files pasted from the clipboard; Open image… keeps the plain create, so a taken name there is still an error (the finding named dropped images only; say if Open image should number too, it is one call).
4. P3, pin: workspace `slint` and `slint-build` are `~1.19`, with a comment that `unstable-winit-030` (the drop hook in `accept_drops`) must be rechecked on each Slint upgrade. `Cargo.lock` still resolves 1.19.1.
5. P3, files on the clipboard: `clipboard_content()` replaces `clipboard_image()`; on `ContentNotAvailable` it tries `clipboard.get().file_list()` and a non-empty list goes to `Ctx::import` as if dropped (so Explorer-copied images and Project folders work, and anything else is listed as not opened). Otherwise the old message stands.

## Blockers / Challenges

- `slint` 1.19.1 does not deliver OS file drops by itself; the way through is its `unstable-winit-030` feature (see Review Notes), which is an unstable API.
- A first smoke run could not tell "filled the empty tab" from "added a tab" through `list_tabs` (it hides empty tabs); screenshots before and after the drop settle it.
- The smoke test drives the real desktop (mouse and keyboard input, the foreground window), so it needs an unlocked interactive session; it is a scratch script (`.scratch/tests/.../08-smoke.py`, `08-dragsrc.ps1`), not part of the repository's tests.

## Commits

- 72752c5 feat: paste images and drop files or Project folders into tabs (ticket 08)

## Time Spent

24m (ticket-start.js to ticket-complete.js)
