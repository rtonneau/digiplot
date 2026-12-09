# Ticket 02: editor-into-core

**Status:** ✅ Done

## Local Test Result

Ran the whole Verification Step chain (output in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/02-verify.txt`): wasm32 build and clippy of `digiplot-core --no-default-features` clean; `cargo test -p digiplot-core --no-default-features` 361 passed; `cargo fmt --check`, `cargo clippy --all-targets -D warnings` clean; `cargo test` (all features) 102 desktop + 465 core + 10 + 28 (mcp) + 6 = 611 passed, 0 failed (>= 602). The final git-diff filter printed nothing: `main.rs`, `tabs.rs`, `control.rs`, `settings.rs` are untouched.

## Review Notes

State.rs and view.rs moved to `digiplot_core::editor` (`mod.rs`, `view.rs`, `pub mod editor` in lib.rs), only `digiplot_core::` paths became `crate::`. Desktop `state.rs` keeps `pub use digiplot_core::editor::*`, `open_folder*`, `export_all_message`, `export_to_*` and their tests; `view.rs` is a re-export. `report_url` moved to core (the OS string is still built in main.rs). One test (`a_new_dataset_takes_the_settings_defaults_and_traces_with_them`) uses the desktop `Settings`, so it stayed in the desktop `state.rs` tests; the rest moved with the code.

## Blockers / Challenges

None beyond the Settings-dependent test noted above.

## Commits

- f5f62a4 refactor(core): move UI-free editor logic into digiplot_core::editor (ticket 02)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
