# Ticket 04: session-storage

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step plus `cargo clippy -p digiplot-core --no-default-features --all-targets -- -D warnings`, chained with `&&`: wasm32 build and clippy of core without default features, `cargo test -p digiplot-core --no-default-features` (382 passed), `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (workspace: 486 + 102 + 28 + 10 + 6 + 1 = 633 passed, 0 failed). Every command exited 0. Output: `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/04-verify.txt`.

## Review Notes

- `Storage` trait (`editor/storage.rs`): `image_stamp`, `read_image` (bytes), `write_project`, `can_save_in_place`; provided `has_images` and `load_image`. Synchronous.
- Design choice: `Session` methods take `&dyn Storage` per call (replacing `FigureImages` and the `has_images` closure) instead of holding a `Box<dyn Storage>`. The desktop `Session` owns the `ProjectFile` and exposes it as a public field used across main.rs and control.rs, so a boxed storage inside the editor session would have meant a larger refactor. Added `Session::save(&mut dyn Storage)` in core.
- `MemoryStorage` (core, no `fs`): wraps `ProjectBytes`; `write_project` replaces project.json and figure files and drops files of unlisted Figures. New images are put with `add_image` when a Figure is added (documented on the trait).
- Desktop: `FolderStorage` enum in `tabs.rs` (shared borrow to read, exclusive to write; a write through a shared one errors). `tabs::Session::save()` is used by the agent save in `control.rs`. The window's own save (main.rs) still calls the guard with overwrite choice, then `saved_as`.
- Tests: two core tests with `MemoryStorage` (open, add, switch, edit, undo, save, dirty/saved; removed figure save prunes history), session tests moved onto a `MemoryStorage`-backed host, one desktop test for `FolderStorage`.
- Behaviour note: a folder image read error is `BadImage(path, msg)` as before; decode errors now label with the Figure's image key instead of the full path.

## Blockers / Challenges

None

## Commits

- 8a59ee3 feat(core): Storage trait with MemoryStorage; desktop FolderStorage (ticket 04)

## Time Spent

6m (ticket-start.js to ticket-complete.js)
