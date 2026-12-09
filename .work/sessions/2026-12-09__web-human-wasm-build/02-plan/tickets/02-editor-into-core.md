# Ticket 02: editor-into-core

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] The UI-free logic of `crates/digiplot/src/state.rs` and `view.rs` lives in a new `digiplot_core::editor` module with its unit tests, and builds without default features. That covers Mode, Brush, Calibrate, Selection, Drag, Action, Scene, hit-testing, snap, readouts, point and tree rows, side-panel logic, shortcuts, field text, the hint and shortcut texts, PRESET_COLOURS and View
- [ ] Desktop-only helpers stay in the desktop crate: `open_folder*`, the `export_to_*` path messages and `report_url`'s OS source
- [ ] The desktop's `state.rs`/`view.rs` keep only re-exports plus the desktop helpers. `git diff` of `main.rs`, `tabs.rs`, `control.rs` and `settings.rs` changes only `use` lines
- [ ] No behaviour change: 602 or more tests pass, the moved tests now under `digiplot-core`

**Files to Touch:**
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot-core/src/editor/view.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/view.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot/src/settings.rs`

**Verification Step:**

Run:
```bash
cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown && cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings && cargo test -p digiplot-core --no-default-features && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && git diff -U0 HEAD -- crates/digiplot/src/main.rs crates/digiplot/src/tabs.rs crates/digiplot/src/control.rs crates/digiplot/src/settings.rs | grep -E '^[+-][^+-]' | grep -vE '^[+-]\s*(use |pub use |\}|[A-Za-z_:, {}]*,?$)' | head
```

Expected:
all cargo commands exit 0 with 602 or more passed; the final diff filter prints nothing (only use lines changed)

**Notes:**

This is a pure move with no logic edits.
