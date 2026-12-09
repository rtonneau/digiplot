# Ticket 05: project-file-zip

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] Core writes a Project file (`.digiplot.zip`) in memory: one top-level `<name>.digiplot/` folder holding exactly the Project folder's contents. Reading accepts that wrapped layout and also an unwrapped zip with `project.json` at the root, so a hand-zipped folder opens either way
- [ ] Reading rejects, each with its own `IoError` and a test: absolute or `..` paths, duplicate names, a missing `project.json`, more than 2,000 entries, any entry over 200 MB uncompressed, and over 1 GB uncompressed in total (a zip bomb)
- [ ] Round trips use every golden fixture: folder → zip → `MemoryStorage` session gives identical `project.json`, image bytes and golden exports. A zip made by an external zip tool from a fixture folder also opens
- [ ] `classify_dropped` accepts `.digiplot.zip` (tested). The desktop adds Open Project file… to the Start page and File menu, which unzips to a new Draft through tested core and tabs functions, and Save as Project file…, which writes the zip
- [ ] Core still builds, lints and tests without default features and for wasm32, and the workspace has 602 or more passing tests

**Files to Touch:**
- `Cargo.toml`
- `crates/digiplot-core/Cargo.toml`
- `crates/digiplot-core/src/project_file.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`
- `about.toml`

**Verification Step:**

Run:
```bash
cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown && cargo clippy -p digiplot-core --no-default-features --target wasm32-unknown-unknown -- -D warnings && cargo test -p digiplot-core --no-default-features && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
every command exits 0; project_file round-trip, limit, path-safety and classify_dropped tests pass

**Notes:**

Use `zip` with `default-features = false` and pure-Rust deflate. The external-tool zip test can build its zip with the `zip` crate in the test, using the layout `Compress-Archive` produces (unwrapped, backslash-free names). Check that `about.toml` accepts the new crates' licences. Before closing the ticket, also open the app by hand, use Open Project file and Save as Project file once, and note the result in the commit log.
