# Ticket 05: ui-shell

**Status:** ✅ Done

## Local Test Result

Verification Step, run from the repository root (full output in
`.scratch/tests/2026-12-07__standalone-mvp/evidence/05-verification.txt`):

```
$ cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build -p digiplot
clippy: clean (no warnings)
digiplot (bin) tests:   14 passed (view.rs)
digiplot-core tests:    58 passed
literarthur_import:     1 passed, 1 ignored (the --ignored end-to-end test, not run here)
doc-tests:              0
build -p digiplot:      Finished
exit=0
```

Smoke launch (`.scratch/tests/2026-12-07__standalone-mvp/05-smoke.ps1`; results in
`evidence/05-smoke.txt` and `evidence/05-smoke-winit-software.txt`). The script draws a 600×400
plot PNG, writes two hand-made Project folders (`smoke-full.digiplot`, no crop;
`smoke-crop.digiplot`, crop x 40, y 10, 300 × 200), starts `target/debug/digiplot.exe <folder>`,
waits 5 s, captures the window and kills the process:

```
smoke-full (default renderer, femtovg):          alive=True title='smoke-full - digiplot' killed after 5 s
smoke-crop (default renderer, femtovg):          alive=True title='smoke-crop - digiplot' killed after 5 s
smoke-full (SLINT_BACKEND=winit-software):       alive=True title='smoke-full - digiplot' killed after 5 s
smoke-crop (SLINT_BACKEND=winit-software):       alive=True title='smoke-crop - digiplot' killed after 5 s
```

stderr was empty for all four runs (no panic). Screenshots: `05-shell.png` (= `05-smoke-full-winit-software.png`:
toolbar, canvas fitted at 149 %, side panel, status line) and `05-smoke-crop-winit-software.png` (the view
fitted to and clipped at the Crop region, 299 %).

Not verified here (no GUI interaction possible): the interactive run of the ticket's Expected line
(open a PNG through the dialogs, wheel zoom, pans, crop drag, save, reopen) and the About popup. Left to the
parent's manual check.

## Review Notes

Checked against the Acceptance Criteria:

- Slint window with a toolbar: Open image… (rfd file dialog, PNG/JPEG filter, then a folder dialog for where
  to create `<stem>.digiplot/`, via `Project::create`), Open Project… (folder dialog, `Project::open`), Save
  (`Project::save` into the Project's own folder), About (PopupWindow with `AboutSlint` and the Royalty-free
  licence sentence). README has the same note plus usage. `digiplot <folder>.digiplot` also opens a Project at
  start (used by the smoke test). Unsaved changes are confirmed (rfd Yes/No) before Open image, Open Project
  and closing the window. Dialogs are parented to the window (slint feature `raw-window-handle-06`) so they are
  modal, and no `RefCell` borrow is held while a dialog is open.
- Canvas: wheel zooms around the cursor (1.2 per notch: Slint's winit backend reports a line as 60 px,
  checked in i-slint-backend-winit 1.19.1). Middle or right drag pans, Space + left drag pans while the
  canvas has focus, and a left drag pans in Navigate mode. Fit button. The canvas clips; the shown region
  is a clipped Rectangle holding the Image, and at zoom ≥ 3 it uses `image-rendering: pixelated`.
- Crop mode shows the whole image with the current Crop region outlined and the rest dimmed. A left drag
  draws a rubber band; on release the rectangle (clipped to the image, edges rounded to whole pixels,
  at least 2 px) goes through `History::edit(|p| p.set_crop(..))`. The app then returns to Navigate mode,
  showing only the Crop region, fitted. Clear crop also goes through History. Esc cancels the drag or
  leaves Crop mode. Core refusals go to the status line in red.
- `crates/digiplot/src/view.rs`: pure `View` (zoom, offset, viewport, region; `fit`, `zoom_at`, `pan`,
  `screen_to_image`, `image_to_screen`, `set_crop`, `shows`, `drag_area`, `drag_rect`) plus `Rect` and
  `wheel_factor`, with 14 unit tests (round trip, fit centring and margin, zoom anchored at the cursor,
  clamping, pan, crop-aware fit, crop clipping, drag rectangles, wheel factor).
- Title: `<Project name>[*] - digiplot`. Dirty means the History's current Project differs from the
  snapshot taken at load or save, so undoing back to the saved state clears the `*` (ready for ticket 06).

Fixed after self-review:
- The first smoke screenshot showed the image fitted to a transient startup canvas size (56 % in a corner).
  A one-shot "fit pending" became `auto_fit`: the view refits on every canvas resize until the user zooms or
  pans. Window resizes keep a fitted image framed.
- The crop drag now stores its corners in image pixels, so a wheel zoom during the drag doesn't move the
  rectangle.

Prepared for ticket 06: a `Mode` enum in Slint (add calibrate/pick); `drag-start(pan, button, x, y)` /
`drag-end` / `moved` callbacks that give Rust raw canvas positions. A right press with no movement can be
told apart as a right-click (delete Point). The canvas exposes `zoom`/`offset-x`/`offset-y` and draws in image
coordinates, so markers can be placed as `offset + p * zoom` without per-pan model updates. A FocusScope on
the canvas is ready for Delete, Ctrl+Z and Ctrl+Y. The side panel has a marked place for the Calibration,
Datasets and metadata groups. `digiplot-core` is unchanged and still has no Slint dependency.


**Parent (acceptance):** base 095d24f7efffcf1601658fd4f2102c4819e7db9a, no pre-existing changes. The parent re-ran fmt/clippy/test (14 view + 58 core) and viewed the screenshot 05-shell.png: toolbar, fitted canvas, side panel, status line and title are right. Independent reviewer skipped: the change is confined to the UI crate, the coordinate maths is unit-tested, and core is unchanged. Ticket 06 (interactions across UI and core) gets the independent review. Known gap: interactive checks (dialogs, wheel zoom, pan, crop drag, save/reopen, About) are not exercised by an agent and are left to the user's manual check at finish. Accepted.

## Blockers / Challenges

- Slint 1.19.1 (current stable) with its default features (backend-winit, femtovg and software
  renderers) built and ran on this Windows machine as is; only `raw-window-handle-06` was added, for rfd.
  No renderer change needed.
- Screenshots: `CopyFromScreen` captured the desktop wallpaper, not the window (the session's screen
  region didn't show it). `PrintWindow(PW_RENDERFULLCONTENT)` captured the frame but a blank client area
  under the default femtovg (OpenGL) renderer, as expected for a GL surface. Those captures are kept as
  `evidence/05-smoke-*-femtovg-printwindow-blank.png`. The screenshots therefore come from a second run with
  `SLINT_BACKEND=winit-software`, the same UI code under Slint's software renderer. The default-renderer
  runs were checked for liveness, title and stderr only.
- Space + drag uses a FocusScope on the canvas, which takes focus on click and after each toolbar
  action. If focus is elsewhere, Space does nothing (by design, so Space can't press a focused button).
- `Cargo.lock` grows by about 5,900 lines from the Slint and rfd dependency trees.

## Commits

- 35de148 feat(ui): Slint shell with project open/save, zoomable canvas and crop (ticket 05)

## Time Spent

17m (ticket-start.js to ticket-complete.js)
