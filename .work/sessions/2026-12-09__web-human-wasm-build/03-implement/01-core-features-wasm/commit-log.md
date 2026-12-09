# Ticket 01: core-features-wasm

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step as one `&&` chain (log: `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/ticket01-verify.log`), exit 0:
`rustup target add wasm32-unknown-unknown && cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown && cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings && cargo test -p digiplot-core --no-default-features && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`

- wasm32 build and clippy `-D warnings`: clean.
- `cargo test -p digiplot-core --no-default-features`: 263 lib + 7 golden_exports (in-memory and golden tests) + literarthur_import, all pass.
- Workspace `cargo test`: 200 + 367 + 10 (golden_exports, folder tests included) + 1 + 28 + 6 = 612 passed, 0 failed (>= 602).
- Goldens were generated with the unchanged code (`export_all`) before any refactor; both paths reproduce them byte for byte.

## Review Notes

AC1: features `fs`, `control` (= fs + agent), `agent` (= base64), all default; lib.rs gates `control`, `agent_view` and the fs re-exports; folder I/O in io.rs/export.rs/overlay.rs is `#[cfg(feature = "fs")]`. The workspace dependency is `default-features = false`; `digiplot` and `digiplot-mcp` ask for all three features explicitly.
AC2: in memory: `Project::from_bytes`/`to_bytes` (`ProjectBytes`), `Project::from_image_bytes`/`pasted_from_image_bytes` (time passed in), `Figure::from_image_bytes`, `Figure::decode_image`/`file_key`/`image_key`, `checked_image_bytes`, `decode_image_bytes`, `overlay_png_bytes`, `export_figure_bytes`, `export_all_bytes`. `Project::open` and `export_all` now go through the same code (`open_source` with a `ProjectSource` folder/map, and `export_all_with`). Time is never read in the library.
AC3/AC4: three fixtures under `tests/fixtures/projects/` (format-1; multi-figure format-2 with log y, Rotation correction, several Datasets; Trace zones with crop and trace settings), a `.gitattributes` there (`* -text`) so goldens survive autocrlf. `tests/golden_exports.rs` compares folder and in-memory exports byte for byte, plus round-trip, create-from-bytes and error tests.
AC5: all verification commands pass (see above).
Not done: the fs-only unit tests in export.rs/overlay.rs are gated, so they do not run under `--no-default-features` (they need a disk); the in-memory behaviour is covered by golden_exports.rs.

## Blockers / Challenges

None. (The fixtures were made with a throw-away generator test, deleted after use; the goldens come from `export_all` before the refactor.)

## Commits

- 4224462 feat(core): feature-gate fs/control/agent, in-memory Project API, golden exports (ticket 01)

## Time Spent

10m (ticket-start.js to ticket-complete.js)
