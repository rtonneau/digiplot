# Ticket 05: desktop-icon-toolbar

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Below the tabs, the desktop shows the same Toolbar as the web, with the same icons from `assets/icons/`: Undo and Redo (icons), Calibrate, Navigate, Pick, Marker and Zone (icon + label), the Snap magnet toggle with a ▾ popup holding the Grid / Lines / Markers checkboxes (disabled while Snap is off), and Save (icon; same action as Ctrl+S). Each has a tooltip.
- [ ] The former View row (Loupe Off/2×/4×/8×, always on) moves from above the tabs to an options row below the Toolbar. Its Snap controls are removed (now on the Toolbar).
- [ ] The menu bar is unchanged. The desktop Datasets panel's Snap options section (if any) stays in sync.
- [ ] App-level Rust tests: turning Snap off disables the Grid/Lines/Markers state, and the toolbar Save callback runs the same action as Ctrl+S. The existing desktop tests pass.
- [ ] A manual run shows the layout matching the web page; the tooltips and the popup look are checked manually.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot && cargo build -p digiplot
```

Expected:
All checks pass, and the app builds. Launching `target/debug/digiplot.exe` with an image shows the icon Toolbar, the Snap ▾ popup and the Figure side item.

**Notes:**

Slint: `Image { source: @image-url("../../../assets/icons/undo.svg"); colorize: Palette.foreground; }` inside a small `IconButton` component (icon + optional label + tooltip). Slint has no native tooltip in 1.19: reuse whatever the `SideItem` `tip` uses. For the ▾ use a `PopupWindow` anchored under the button. The existing `ToolbarToggle` component may be reused or replaced.
