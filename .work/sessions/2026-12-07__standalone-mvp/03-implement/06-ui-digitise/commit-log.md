# Ticket 06: ui-digitise

**Status:** ✅ Done

## Local Test Result

Verification Step, run from the repository root (full output in
`.scratch/tests/2026-12-07__standalone-mvp/evidence/06-verification.txt`):

```
$ cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build -p digiplot
clippy: clean (no warnings)
digiplot (bin) tests:   35 passed (14 view.rs + 21 state.rs)
digiplot-core tests:    59 passed (58 + export_order_sorts_by_rounded_x_ties_in_pick_order)
literarthur_import:     1 passed (fixture_is_current: the Export is still byte-identical), 1 ignored
build -p digiplot:      Finished
exit=0
$ cargo test -p digiplot-core --test literarthur_import -- --ignored
literarthur_imports_the_fixture ... ok          exit=0
```

Smoke launch (`06-smoke.ps1`, results in `evidence/06-smoke.txt`, `evidence/06-smoke-winit-software.txt`):
the scratch helper `06-e2e/` (own `[workspace]`, path dependency on digiplot-core, built into
`target/scratch-06`) makes `06-smoke/06-sample.digiplot` from ticket 05's plot PNG with
`Project::create`, a complete linear Calibration (x 0–10, y 0–6), Datasets `OH` (6 Points on the
curve) and `H2O2` (4 Points, picked out of x order) and every metadata field but snap-x.

```
06-sample (default femtovg renderer):      alive=True title='06-sample - digiplot' killed after 5 s
06-sample (SLINT_BACKEND=winit-software):  alive=True title='06-sample - digiplot' killed after 5 s
```

stderr empty for both. Screenshot `06-digitise.png` (software renderer): crosses with their tags
(`X1 = 0.0` below, `Y1 = 0.0` above the shared origin), markers in each Dataset's colour, the point
list of `OH` sorted as exported, the metadata panel with the digitise command, status line.

End-to-end core check (`06-e2e.ps1`, `evidence/06-e2e.txt`): on the same Project, `save_export` and
`save_overlay` wrote `fig-2.json` and `fig-2.overlay.png` (copy: `06-e2e-overlay.png`); the base
`06-e2e-base/` (fresh, under scratch; set up as in `literarthur_import.rs`) imported it with the
real `literarthur --root <scratch base> digitise Doe_2020 …/fig-2.json --page 3 --type gvalue --x dose
--x-unit Gy --y-unit 'molecules/100 eV' --figure 'Fig. 2' --source main --note …`:

```
added 10 record(s), skipped 0 already present
added 0 record(s), skipped 10 already present        (second import)
check --paper 2020_Doe_fixture --json: {"errors":[],"papers":1,"warnings":[]}
digitised/fig-2.json identical to the Export: True
```

Scripted GUI drive (`06-drive.ps1`, `evidence/06-drive.txt`, screenshots `06-drive-*.png`, status
lines collected in `evidence/06-drive-status-lines.png`): Win32 mouse and key messages posted to
the real window (software renderer) on a fresh uncalibrated Project, from client coordinates of
the fitted image:

- Export JSON before calibrating: red status `cannot export: the calibration is incomplete: X1,
  X2, Y1 and Y2 are all required`, no file.
- Calibrate: 4 clicks + typed values (numpad keys) + Enter set X1 0, X2 10, Y1 0 (at X1's
  origin), Y2 6: `Y2 = 6.0 set. The Calibration is complete.`
- Pick: 3 clicks (first creates `dataset 1`), drag of a Point, right-click deletes one; toolbar
  Undo restores it. Point list sorted by x with pick numbers 3, 1, 2.
- Export JSON wrote `06-drive.json` (path in the status line); Save cleared the `*`; `project.json`
  read back with the 4 Calibration points and 3 Points.
- Click a Point + Delete key: `*` set, 2 Points; Ctrl+Z: 3 Points, `*` cleared (back to the saved
  state); Ctrl+Y: 2 Points, `*`; Ctrl+Z: clean again.
- Metadata Page `7` + Enter: `*`, command gains `--page 7`; then `71.5`: red `Refused: page: `71.5`
  is not a whole number (0 or more)`, field reverts to 7.
- Export Overlay wrote `06-drive.overlay.png` (path in the status line).

Not verified here: Copy command (the clipboard is unavailable to every process in this session:
Windows Forms `Clipboard.SetText` fails, `Get-Clipboard` returns nothing), the log10 checkboxes,
the Datasets panel buttons (typing letters by posted keys depends on the keyboard layout), the
metadata combo boxes and the default femtovg renderer beyond liveness. Left to the manual check.

## Review Notes

Checked against the Acceptance Criteria:

- Calibrate mode: slot buttons X1 X2 Y1 Y2 (choosing one enters Calibrate mode); a click places the
  current slot as a pending orange cross `X1 ?`, focuses the value field; Enter or Set commits it
  through `History::edit(|p| p.calibration.set_point(..))`, then the next unset slot follows. A
  value can be retyped for a set slot without clicking; Clear clears the slot; a drag on a cross
  moves it (value kept). `x log10` / `y log10` checkboxes call `set_x_scale`/`set_y_scale`; a
  refusal is shown and the box resyncs. Every core error goes to the status line in red.
- Datasets panel: list (colour swatch, name, Point count; click selects the active one), a name
  field with Add / Rename / Delete; names checked by core (`Refused: a dataset named … already
  exists`, blank). Pick mode without a Dataset: the first click creates `dataset 1` with the Point
  in one undo step, and the status line says so (chosen over a prompt: no extra dialog).
- Pick mode: click adds; drag on a Point (8 screen px hit radius, the active Dataset first) moves
  it; right-click without movement (4 px slop) or Delete removes it. Points of all Datasets are
  drawn in `dataset_colour`, the active Dataset on top and larger, the selected Point ringed. The
  point list shows the active Dataset's (x, y) via core `dataset_values` + `format_value`, in Export
  order via the new core `export_order`, `—` until the Calibration is complete; a row click selects.
- Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z on the canvas (plus Undo/Redo buttons, Ctrl+S save) through
  `History`; the title `*` compares with the saved snapshot. Saving stays explicit.
- Metadata panel: every field; Source, Type and x as ComboBoxes with a first `(unset)` choice;
  text fields commit on Enter or focus loss; page must be a whole number; snap-x a comma-separated
  list of finite numbers. The `digitise_command` line (Export path in the Project folder) sits in a
  read-only, selectable, wrapping TextEdit with a Copy command button (Slint's own `copy()`, no new
  dependency).
- Export JSON / Export Overlay call `save_export` / `save_overlay` on the Project folder and report
  the paths; the file names are shown in the panel.

Structure: `src/state.rs` (new, pure, 21 tests) holds the mode/pointer state machine
(`Drag::press/moved/release` returning an `Action`), hit-testing of Points and crosses, the click
threshold, the Calibration slot sequence, the selection rules, number/snap-x parsing, metadata
field text, key shortcuts and the point rows. `main.rs` applies the Actions through `History` and
pushes the state to the window (list models are only replaced when their rows change; metadata
text fields only when their text changes, so a refresh never overwrites typing). Core change:
`export_order` (public, tested) is now the one sort rule used by `export_wpd` and the point list;
the committed fixture still matches byte for byte. README usage updated (outside the ticket's
file list; it said picking "comes next").

Fixed after self-review and the GUI drive:
- X1 and Y1 at the same origin: a click to place Y1 hit the X1 cross and selected X1 instead. Now,
  while the current slot is unset, clicks always place it (`Scene::placing`, tested); crosses are
  hit only when no unset slot is being placed.
- X1 and Y1 tags overlapped at a shared origin: X tags now sit below the cross, Y tags above.
- The second side column was taller than the window and pushed the status line off the bottom
  (and moved the canvas between frames): the Project group is merged into "Project and export",
  zoom and cursor (with calibrated values) moved to the right of the status line.
- Switching between Navigate, Calibrate and Pick no longer refits the view (only entering or
  leaving Crop mode changes the region shown).
- `Ctx::update` defers itself (zero timer) if the App is already borrowed, so a focus-change
  callback during an update cannot panic.


**Parent (review and acceptance):** base c9c34b0cd1acbfd6e3033a806a8c94454a5406ec. Pre-existing change: `.session-config.json` only (gps state). README.md usage edit accepted as in scope.
Independent review (Opus, fresh context): Acceptance Criteria met, 2 findings, both P3:
- main.rs delete_selected: Delete during a Point drag moved another Point → fixed by the parent: no delete while dragging.
- main.rs history_step: Calibrate mode had no slot after undoing the last point → fixed by the parent: new `Calibrate::after_history`, plus test `calibrate_after_undo_takes_the_unset_slot`.
One correction pass. Re-review found nothing new. Parent verification after the fix: evidence/06-fix-verification.txt (fmt, clippy, tests 36 + 59 + 1, build: exit 0). The parent viewed 06-digitise.png.
Open, for the user's manual check: the log10 checkboxes, metadata combo boxes, Datasets Add/Rename/Delete buttons, Copy command, and the default femtovg renderer under interaction. Accepted.

## Blockers / Challenges

- Posted main-row digit keys were translated with this machine's keyboard layout (`0` typed `§`),
  so the drive types digits with numpad virtual keys. Posted Ctrl+Z did nothing because winit reads
  Ctrl with `GetKeyState`; the drive shares its input state with the window thread
  (`AttachThreadInput` + `SetKeyboardState`) to send real Ctrl chords.
- PrintWindow with the software renderer shows regions not repainted in the last frame as blank
  (the status line came out empty): the drive forces a full frame (1 px resize and back) before
  each capture. A UI Automation probe of the window hung and was stopped.
- The clipboard is not usable from this session, so Copy command is unverified (see above).
- Window: preferred 1480 × 940 (two side columns); min width 1000.

## Commits

- d23f1d5 feat(ui): calibrate, pick, datasets, metadata and exports in the Slint UI (ticket 06)

## Time Spent

36m (ticket-start.js to ticket-complete.js)
