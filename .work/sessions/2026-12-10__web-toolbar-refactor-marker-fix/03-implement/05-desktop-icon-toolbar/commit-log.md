# Ticket 05: desktop-icon-toolbar

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot && cargo build -p digiplot`: exit 0; 127 tests passed (125 existing + 2 new: `the_toolbar_save_runs_the_ctrl_s_action`, `snap_off_disables_the_grid_lines_and_markers_boxes`); clippy clean; build ok. Output: `.scratch/tests/2026-12-10__web-toolbar-refactor-marker-fix/evidence/05-verify.txt`.
Manual run (debug build, `LOCALAPPDATA` pointed at the scratch dir, a copy of a .digiplot Project): screenshots `evidence/desktop-toolbar.png` (no Project: Toolbar disabled, Start page) and `evidence/desktop-toolbar-project.png` (Toolbar under the tab, Navigate lit, Snap lit, Loupe row below). The tooltip of the Snap chevron showed under it.

## Review Notes
Parent: base a4d7b59889aeb7c6a4e8327599522073b6472f3c; pre-existing changes: only gps session state, owned by the scripts. Mode: delegate.

Review rounds: 0 (implementer self-check).
- AC1: Toolbar below the tab strip, same icons from `assets/icons/` via `IconButton` (Image + colorize Palette.foreground): Undo, Redo (icons), Calibrate | Navigate, Pick, Marker, Zone (icon + label) | magnet + chevron split button with a PopupWindow of Grid/Lines/Markers CheckBoxes (`enabled: root.snap`) | Save (icon, calls `save-project`, the callback the File > Save item and Ctrl+S's `c.save()` use). Tooltips: one window-level tooltip (same texts as web/src/toolbar.ts), shown under the hovered button. Seen in the screenshots.
- AC2: the Loupe row (Off/2x/4x/8x, always on) moved below the Toolbar, unchanged; its Snap controls and `ToolbarToggle` with its tooltip are removed. The cursor readout that sat on the old mode-button row now sits at the right of the options row (the old row is gone).
- AC3: MenuBar untouched; the Settings dialog's Grid/Lines/Markers boxes bind the same `snap-grid/lines/markers` properties as the popup, so they stay in sync.
- AC4: the two tests above. They read `ui/app.slint` as text (as the existing side-panel test does) plus App state; a Save test cannot click the Slint button headless.
- Added: Toolbar buttons are disabled without a Project (as on the web); the old Snap toggle was always enabled.


Parent acceptance (review policy risk: desktop UI only; automated verification passing — fmt, clippy, 127 tests, build): accepted. Open gap carried to finish: Snap ▾ popup look, Snap-off greying and tooltips not seen in a real run (manual check by the user).

## Blockers / Challenges

- The PopupWindow (Snap options) was NOT confirmed visually: my synthetic click on the chevron did not open it in the one screenshot I got, and the screen was then used by someone else (Windows search open), so I stopped GUI automation. It compiles and mirrors the existing `tab-menu` pattern (`close-policy: close-on-click-outside`), but the popup look, the Snap-off greying and the tooltips of the other buttons need the manual check the ticket asks for (AC5): launch `target/debug/digiplot.exe <x>.digiplot`, click the chevron.
- The synthetic hover/click via mouse_event was unreliable (events lag a frame); do the manual check with a real mouse.

## Commits

- d89de9b feat: the desktop gets the same icon Toolbar and Snap popup (ticket 05)

## Time Spent

9m (ticket-start.js to ticket-complete.js)
