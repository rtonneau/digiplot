# Ticket 07: snap-hover-preview

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` from the repository root: exit 0, output in `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/verify-07.txt`. fmt and clippy clean. Tests: digiplot 198 passed (was 194), digiplot-core 367, plus 1 (1 ignored), 28 and 6 in the other targets, 0 failed. New in state.rs: `the_preview_shows_a_line_and_a_crossing_where_the_click_would_land` (also asserts the preview equals what `snap_calibration` gives the click), `the_preview_is_empty_when_nothing_is_near_or_the_line_is_not_read`, `the_preview_is_empty_with_snap_off_alt_held_or_off_the_image` (the snap closure panics if called, so the detection is skipped), `the_preview_needs_calibrate_mode_and_a_slot`.

Manual check on the real window (debug build, `SLINT_BACKEND=winit-software`, LOCALAPPDATA redirected so the user's settings are untouched, Control port 7997; process killed at the end of each run). Figure: generated `fig.png` (900x560, light-grey 1 px gridlines every 156 x 92 px, black 2 px axes with 8 px ticks, a red curve). Driver and screenshots: `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/07-gui/` (`drive.py`, `make_fig.py`, `fig.png`, `contact.png`, `contact2.png`, `positions.png`, numbered PNGs). What the preview did, Calibrate mode with the X1 slot next, Snap on, Loupe 4x:
- Pointer 6 px from a gridline crossing (`02-hover-crossing.png`): a ring-and-cross marker sits on the crossing, on the canvas and in the Loupe, about 6 px from the pointer (the Loupe's centre crosshair): it visibly jumps onto the crossing. The click then placed X1 at px 392.5, py 224.5, the crossing (`positions.png`).
- Near one vertical gridline only (`03-hover-vertical-line.png`): a plain green cross on the line (no ring), at the line's x and the pointer's y; the click gave px 392.5, py 260.8.
- Near a horizontal gridline only (`03b-...`): no marker (X1 reads x only); the click was placed as it is (px 429.9, py 219.8).
- Axis tick (`04-hover-axis-tick.png`, `04b-...-right.png`): ring marker on the axis/tick junction at the tick's height, on the canvas and in the Loupe; the click gave px 80.0, py 133.5 and px 80.0, py 132.5.
- Nothing near (`05-hover-nothing.png`): no marker; click placed as it is.
- Alt held (`02-hover-crossing-alt.png`): the marker disappears; released (`02-hover-crossing-altup.png`): it is back. Same in a cross drag (`12-drag-alt.png`, `12b-drag-altup.png`).
- Dragging the X1 cross towards a crossing (`11-drag-near-crossing.png`): the ring marker shows on the crossing, canvas and Loupe, while the dragged cross follows the pointer; on release X1 landed at px 236.5, py 316.5, the crossing (`13-after-drag.png`).

What was NOT verified as the user would see it: the Windows session was locked (the foreground window was the lock screen), so no real mouse or keyboard input reached the window and the GL renderer could not be captured. The run drove the window by posting WM_MOUSEMOVE/WM_LBUTTONDOWN/WM_LBUTTONUP/WM_SYSKEYDOWN messages to its HWND and captured it with PrintWindow under the software renderer. Posted WM_MOUSEMOVE with no button held never reached the app (probably dropped by the backend for a cursor that is not really over the window), so the "hover" shots are taken with the left button pressed and the pointer moved within the click slop (a pressed, unmoved pointer is a Drag::Click, which the preview treats as hover; same code path, preview taken at the pointer, the click at the press point, within the 4 px slop). Not checked: a hover without the button with a real mouse; Alt pressed alone on real hardware (the window has a native menu bar, so Windows may take a lone Alt press/release for menu activation: if the Alt key events then do not reach the canvas, the preview still follows Alt on the next pointer move, which carries the modifiers); the GL (default) renderer's look of the marker; light theme.

## Review Notes

Base commit 81ff0ea0012a36c152226103d20288b34f85c475 (tree clean at start). No review rounds yet. Checked against the Acceptance Criteria:
- Pure decision in state.rs: `snap_preview(mode, slot, inside, on, alt, snap: impl FnOnce(slot) -> CalibrationSnap) -> Option<CalibrationSnap>`. It is `None` outside Calibrate, with no slot, off the image, with Snap off or Alt held (the snap closure is not called then, so the detection costs nothing), and when the snap result's kind is `SnapKind::None` (nothing near, or a line the slot does not read); otherwise the marker position (`at`) and kind (Vertical, Horizontal, Crossing). It takes the snap result lazily (closure) rather than as a value so the detection runs only when a marker is possible. Tests: Snap off, Alt held, outside the image, nothing near, a line, a crossing, plus mode/slot.
- Same snap as the click: `App::snap_preview` calls `App::snapped_calibration` (ticket 06's `state::snap_calibration` + `calibration_reads`), which now takes `alt` explicitly (the click paths pass `self.alt`, the Alt at the last release; the preview passes `self.hover_alt`). Slot and `shared`: hovering or pressed-unmoved (`Drag::None | Drag::Click`) uses `calibrate.next_slot()` and `calibrate.shared` at `App.cursor` (None off the image); a cross drag (`Drag::moving_cross()`) uses the dragged slot, the Calibration's `shared_origin` and the drag's current position, as `move_cross` does on release. No preview with the eyedropper armed. Detection runs once per `refresh` (one `snap_to_line` call, the ticket 05 window).
- UI: `SnapMark` component in app.slint (green cross on a line; on a crossing a bigger cross plus a ring), drawn on the canvas above the crosses and in the Loupe through `lx/ly`; `Brand.snap` colour (dark #56d9cf, light #0a8f5a). Properties `snap-visible/-x/-y/-crossing` on ImageCanvas and AppWindow; set in `refresh` (hidden on the Start page).
- Alt: `moved(x, y, alt)` now passes `e.modifiers.alt` (Slint 1.19 fills the modifiers on pointer move events from the window's modifier state: checked in i-slint-core `items/input_items.rs`), and a new `alt-changed(alt)` callback fires from the canvas FocusScope's `key-pressed`/`key-released` (event.modifiers.alt) so pressing or releasing Alt without moving updates the preview. App field `hover_alt`. The key events only reach the canvas while it has the keyboard focus; otherwise the next pointer move corrects it. Alt worked in the window run (see Local Test Result).
- Files: state.rs, main.rs, app.slint (view.rs untouched: the Loupe mapping needed no change). Line endings kept (LF in the working copy for these files, as before).
- Manual check: see Local Test Result; the part that could not be driven as a user would (locked session) is listed there for the parent to ask the user to confirm.

## Blockers / Challenges

The Windows session was locked, so the manual check was driven by posted window messages and PrintWindow (software renderer) instead of real input; see the list of what was not verified in Local Test Result. Posted hover moves with no button were not delivered, so hover was exercised with the left button pressed inside the click slop. `SLINT_BACKEND=winit-software` was needed to capture the client area at all (the GL renderer shows white under PrintWindow). No product decisions needed.

## Commits

- fe3637e feat: Snap hover preview on canvas and Loupe, following Alt (ticket 07)

## Time Spent

20m (ticket-start.js to ticket-complete.js)
