# Ticket 08: snap-help-and-docs

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] New **Help ▸ Shortcuts** menu item opening an in-window dialog listing the keyboard and mouse shortcuts (wheel zoom, pans, Esc, Delete, arrows/Shift nudge, Ctrl+Z/Y/S/V, Alt to place a Calibration point without Snap, and the other shortcuts of `state::shortcut`). The list is built from a const/function in state.rs, and a test checks every shortcut `state::shortcut` accepts appears in it.
- [ ] Entering Calibrate mode, the status line mentions Snap and Alt; the Calibration panel hint mentions that Alt places freely. Both texts come from state.rs consts/functions with a test that they mention "Snap" and "Alt".
- [ ] README "Using the app" describes Snap (what it snaps to, toolbar toggle, Alt), the Export panel's Open Figure folder / Open export folder / Export to…, the "Reopen last tabs at start" setting, and Help ▸ Shortcuts.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `README.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy clean; all workspace tests pass, including the shortcut-list and hint-text tests.

**Notes:**

Read `state::shortcut` and the canvas key/pointer handlers in app.slint rather than guessing the list. Help menu is in app.slint (About, Report a bug); follow the About dialog's pattern. The README currently says Open image "asks where to create its Project folder", which is stale since Drafts (ADR 0009); fix it only if touching that line anyway. The CHANGELOG is written by /gps finish, not here.
