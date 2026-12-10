# Ticket 02: desktop-snap-options

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `crates/digiplot/src/settings.rs` has `snap_grid` (default true), `snap_lines` (default false) and `snap_markers` (default true), with serde defaults. An older settings file loads with those values and keeps its `snap`. The new values save and reload (tests).
- [ ] The View toolbar shows three checkboxes or toggles (Grid, Lines, Markers) next to the Snap toggle, and Settings shows the same. Changing one saves it and applies it right away.
- [ ] Every desktop snap call (Calibration click and drag, Snap preview, Pick click, Point drag, Pick preview, Loupe) passes the options from the settings instead of `SnapOptions::default()`.
- [ ] The preview marker on the canvas and in the Loupe shows Grid snaps in Pick mode (a line or crossing look, like the Calibration preview).
- [ ] The Snap toggle tooltip, Help ▸ Shortcuts entries that mention Snap, and the README "Using the app" describe the main switch and the three options.

**Files to Touch:**
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`
- `README.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
No formatting diff, no clippy warnings, all tests pass, including the settings migration tests.

**Notes:**

The existing Snap toggle (`snap-toggle`, `snap-set` callback, `set_snap` in `main.rs`) and its tooltip (`snap-tip`) are the pattern to follow. Keep the toolbar compact: short labels "Grid", "Lines", "Markers". Disabling the three when Snap is off is optional, at your discretion.
