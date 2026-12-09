# Ticket 04: session-storage

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Core defines a `Storage` trait for what a session needs from where a Project lives: read a figure's image bytes, write the Project (`project.json` plus new figure images), and report whether the Project can be saved in place. The core session is generic over it or holds a `Box<dyn Storage>`
- [ ] Core provides `MemoryStorage` (a map of path to bytes) without `fs`. The desktop's folder storage implements the trait in `tabs.rs`
- [ ] A core test opens a fixture Project into `MemoryStorage`, switches Figures, edits, undoes, saves, and checks dirty and saved state, mirroring the folder-backed Figure-switch tests
- [ ] The desktop behaves as before (all 602 or more tests pass), and core builds, lints and tests without default features and for wasm32

**Files to Touch:**
- `crates/digiplot-core/src/editor/storage.rs`
- `crates/digiplot-core/src/editor/session.rs`
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot/src/tabs.rs`

**Verification Step:**

Run:
```bash
cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown && cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings && cargo test -p digiplot-core --no-default-features && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
every command exits 0; the new MemoryStorage session tests pass; 602 or more passed in the workspace

**Notes:**

Keep the trait minimal and synchronous. The browser gives the whole Project file up front, so no async is needed.
