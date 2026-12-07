# Ticket 05: ui-shell

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `digiplot` opens a Slint window with a toolbar: Open image (PNG/JPEG → new Project via a Save-folder dialog), Open Project, Save, and an About dialog with the Slint attribution
- [ ] The image canvas zooms (mouse wheel, around the cursor) and pans (drag with middle or right button, or Space + drag), with a Fit button
- [ ] Crop mode: drag a rectangle to set the Crop region, plus a Clear crop; the view then shows only the Crop region
- [ ] Screen ↔ image coordinate mapping lives in a pure-Rust helper with unit tests
- [ ] The window title shows the Project name and an unsaved-changes mark

**Files to Touch:**
- `Cargo.toml`
- `crates/digiplot/Cargo.toml`
- `crates/digiplot/build.rs`
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/view.rs`
- `README.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build -p digiplot
```

Expected:
clean checks; the app launches, opens a PNG, zooms, pans, crops, saves and reopens the Project (manual run; screenshot under `.scratch/tests/2026-12-07__standalone-mvp/`).

**Notes:**

Slint under its Royalty-free licence (ADR 0001): keep `digiplot-core` free of Slint; put the attribution in the About dialog and the README. `rfd` for file dialogs.
