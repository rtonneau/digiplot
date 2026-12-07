# Ticket 02: menu-bar

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `AppWindow` has a Slint `MenuBar`. **File:** Open image…, Open Project…, Open Recent ▸, Save (disabled without a Project), Settings…, Quit. **Edit:** Undo, Redo (enabled like the toolbar buttons). **Help:** About (opens the existing About popup, so the Slint attribution stays).
- [ ] Open Recent lists up to 10 Recent Projects (folder name, with the path where Slint allows) newest first, then a separator and Clear list. It is disabled or shows "(empty)" when there are none.
- [ ] Choosing a recent entry asks before discarding unsaved changes and opens it. A folder that fails to open is removed from the list (saved) and the error is shown.
- [ ] Quit asks before discarding unsaved changes, then closes the window.
- [ ] The toolbar no longer has Open image…, Open Project…, Save or About. It keeps Undo/Redo, the modes, Clear crop and Fit.
- [ ] Settings… is wired to a callback; it may show a "coming next" status until ticket 3.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build
```

Expected:
All pass. Running `cargo run` shows the menu bar, and Open Recent lists the Projects opened earlier.

**Notes:**

Check that Slint 1.19.1 supports `for` inside `Menu` (look at the docs in the cargo registry's `slint-1.19.1`) before relying on it. Reuse `Ctx::open_folder` and `confirm_discard`.
