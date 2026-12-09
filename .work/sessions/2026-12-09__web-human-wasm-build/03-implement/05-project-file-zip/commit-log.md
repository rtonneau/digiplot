# Ticket 05: project-file-zip

**Status:** ✅ Done

## Local Test Result

Ran, as one `&&` chain, exit 0 (full output in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/ticket05-verify.txt`):

`cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown && cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings && cargo clippy -p digiplot-core --no-default-features --all-targets -- -D warnings && cargo test -p digiplot-core --no-default-features && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`

- core without default features: 400 lib tests + 7 + 1 + 5 pass.
- workspace `cargo test`: 107 + 504 + 10 + 1 + 8 + 28 + 6 = 664 passed, 0 failed (criterion: 602 or more).
- New tests: 24 in `project_file.rs` (layouts, each rejection, limits), 8 in `tests/project_zip.rs` (every golden fixture folder to zip to `MemoryStorage` Session, golden Exports, external-tool zip, unzip to folder, `classify_dropped`), 6 in `tabs.rs` (save as then open, replace, hand-zipped, bad files write nothing, dialog name).
- `cargo about generate` with the existing `about.toml` succeeds with the new crates (zip MIT, flate2, miniz_oxide, typed-path, constant_time_eq, indexmap, zeroize: all offer an accepted licence); `about.toml` needed no change.
- By-hand check (open the app, Open Project file..., Save as Project file... once): PENDING for the parent/user; I cannot click the GUI. The open and save paths are covered by unit tests in core and `tabs.rs` (`open_project_zip`, `save_project_zip`, `project_zip_target`); the dialogs and menu wiring in `main.rs` and `app.slint` compile and lint but were not run.

**Correction pass 1:** `MemoryStorage::read_image` and `image_stamp` now fall back to the top-level `image_file` for a format-1 Project, and `write_project` moves that image into its Figure's folder (the migration a folder save does). The test-side `with_images_in_figure_folders` copy is removed from `tests/project_zip.rs`; new test `a_format_1_project_file_opens_in_a_memory_session` (format-1 fixture, to_zip, from_zip, session opens, image bytes read, write migrates). The `ZipNoProjectFile` message got its missing `\` continuation. Re-ran the full chain above plus `cargo clippy -p digiplot-core --no-default-features --all-targets -- -D warnings`: exit 0, workspace 107 + 504 + 10 + 1 + 9 + 28 + 6 = 665 passed (output in `evidence/ticket05-verify-2.txt`). By-hand GUI check still pending.

## Review Notes

- AC1: `ProjectBytes::to_zip(name)` writes `<name>.digiplot/<contents>` (deterministic); `from_zip` accepts wrapped (any folder name) and unwrapped zips, tolerating `\` names, `./`, folder entries and `__MACOSX/`.
- AC2: separate `IoError` variants with tests: `ZipUnsafePath` (absolute, drive letter, `..`, empty part), `ZipDuplicateEntry`, `ZipNoProjectFile`, `ZipTooManyEntries(2000)`, `ZipEntryTooLarge(200 MB)`, `ZipTooLarge(1 GB)`, plus `BadZip`. The size limits are tested through an internal `Limits` (small values) and the constants are asserted; sizes are checked on the bytes really read, not the declared size. The zip crate silently keeps one entry per name, so duplicates are detected with `has_duplicate_names()` (the test patches a name in the raw bytes), and a second check catches names equal after normalising.
- AC3: every golden fixture round trips folder, zip, bytes, `MemoryStorage` Session with identical `project.json`, image bytes and golden Exports; an external-tool-style zip (unwrapped, directory entries) and a wrapped one open.
- AC4: `Dropped::ProjectFile` and `classify_dropped` (tested; also refuses a plain `.zip` and a missing file). Desktop: Open Project file... (Start page button, File menu, drop) unzips to a new Draft via `tabs::open_project_zip` (reads and validates in memory first, so a bad file writes nothing); Save as Project file... (File menu) via `tabs::save_project_zip` (temp file then rename). Save as saves unsaved changes first (a Draft asks for its name then), since the zip holds the folder as on disk.
- AC5: wasm32 build and clippy, no-default-features clippy and tests, workspace 664 tests: see above.
- Added public API: `project_file::{FILE_SUFFIX, MAX_*, is_project_file_name, project_file_stem}`, `ProjectBytes::{to_zip, from_zip}` and (fs) `from_folder`, `write_new_folder`; `first_free_name` is now `pub(crate)`. `zip` and `flate2` (rust_backend) are workspace dependencies, `zip` also a dev-dependency of `digiplot` for tests.
- The format-1 limit noted earlier is fixed in correction pass 1 (see Local Test Result).

## Blockers / Challenges

- The zip 9 crate dedupes entry names on read, so a duplicate was invisible in my first loop; fixed with `has_duplicate_names()`.
- The by-hand GUI check could not be done here (see Local Test Result).

## Commits

- 21f9438 feat: Project file (.digiplot.zip) in core with upload safety limits; desktop open/save/drop (ticket 05)

## Time Spent

15m (ticket-start.js to ticket-complete.js)

**By-hand GUI check (user, 2026-12-09):** the user's first try used the installed 0.2.0 build (no Project file support). With the branch build, the user's desktop **Save as Project file…** wrote `pasted-20261209-131624.digiplot.zip` (wrapped layout: `<name>.digiplot/project.json`, `figures/<slug>/figure.json`, `image.png`). The parent opened that zip with the wasm binding's `openProjectFile`: 2 Datasets with 40 Points each, Trace zones kept, exportAll fine. The desktop **Open Project file…** has not been confirmed by the user, but core and the web read the desktop-written zip.
