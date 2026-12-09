# Ticket 03: session-extract

**Model:** heavy
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] `digiplot_core::editor::session` holds what `Session`/`Tab` keep that is not storage: History, saved Project, active Figure, View, auto-fit, image, Image colours, parked Figures (`FigureKey`/`FigureState`), Figure switching, resync, step (undo/redo) and the dirty logic. These are no longer defined in `crates/digiplot/src/tabs.rs`
- [ ] In this ticket the core session still receives the image and saves through closures or a value the desktop passes in. No new storage abstraction yet
- [ ] `crates/digiplot/src/tabs.rs` keeps the `Tab`/`Session` public API used by `main.rs` and `control.rs` (same names and signatures) and adds the folder concerns: `ProjectFile`, Drafts, autosave, disk stamps, moves, two-writer guard
- [ ] The existing `tabs.rs` tests that cover Drafts, autosave, the two-writer guard, Figure switching and moves pass unchanged. Session-logic tests move to core
- [ ] Core still builds, lints and tests without default features and for wasm32, and the workspace has 602 or more passing tests

**Files to Touch:**
- `crates/digiplot-core/src/editor/session.rs`
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/control.rs`

**Verification Step:**

Run:
```bash
cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown && cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings && cargo test -p digiplot-core --no-default-features && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
every command exits 0; 602 or more passed

**Notes:**

Behaviour-preserving extraction only. If a function mixes disk access and session logic, split it at the disk call and leave the disk half in `tabs.rs`.
