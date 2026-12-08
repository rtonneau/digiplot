# Ticket 08: paste-and-drop

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Spike result recorded in the commit log: whether Slint 1.19.1 on Windows delivers file drops and clipboard images; a platform crate used only if needed.
- [ ] Ctrl+V with an image on the clipboard creates `pasted-<timestamp>.digiplot/` (image as PNG) in the default Project folder, asking for one if unset.
- [ ] Dropped PNG/JPEG files each become a Project; a dropped `.digiplot` folder or its `project.json` opens it; an already-open Project switches to its tab.
- [ ] On an empty Start page the import fills that tab; elsewhere it opens new tabs.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/Cargo.toml`
- `crates/digiplot-core/src/io.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass; tests cover pasted-Project naming/creation from an image buffer and classification of dropped paths.

**Notes:**

If neither Slint nor a crate can receive drops on Windows, stop and report as blocked rather than shipping a half feature.
