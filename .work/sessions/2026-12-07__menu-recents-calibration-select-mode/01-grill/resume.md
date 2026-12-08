# Session: menu-recents-calibration-select-mode

**Date:** 2026-12-07T15:34:12.705Z
**Status:** Grill phase complete

## Problem Statement

digiplot has no menu bar, no way to reopen recent Projects, and no settings that last between launches. Calibrating means placing one point, typing its value, then placing the next, which breaks the flow of clicking the four axis ticks. And no mode lets the user select a Point without risking an accidental add: Pick mode adds a Point on every click on empty canvas.

## Context & Constraints

- **Current behavior:** A button toolbar holds Open image…, Open Project…, Save, Undo/Redo, the modes (Navigate, Crop, Calibrate, Pick), Clear crop, Fit and About. In Calibrate mode the user clicks to place the current slot (X1/X2/Y1/Y2 buttons pick the slot), types its value, presses Enter, and goes on to the next unset slot. Navigate mode only pans. The Loupe factor and Always show are in memory only and reset at every launch.
- **Pain point:** Calibration means switching between mouse and keyboard four times. There are no recent files and no persistent preferences. Selecting a Point needs Pick mode, where a mis-click adds a Point.
- **Dependencies:** `digiplot-core` stays UI-free and unchanged here: `CalibrationPoint` always carries a value, and the Export, `project.json` and the Overlay do not change. Recent Projects and Settings are app-only (not LiterArthur-facing), so they live in the `digiplot` crate. The Slint attribution (ADR 0001) stays reachable through Help → About.
- **Tech stack:** Rust 2024 workspace; Slint 1.19 (`MenuBar` on the Window, `PopupWindow` or a dialog for Settings); rfd for file and folder dialogs; serde_json (already used by core) for `settings.json`.

## Success Metrics

- The window has a menu bar. **File:** Open image…, Open Project…, Open Recent ▸ (up to 10 Projects, newest first, plus Clear list), Save, Settings…, Quit. **Edit:** Undo, Redo. **Help:** About. The toolbar no longer has Open/Save/About.
- Opening or creating a Project puts its folder at the top of Recent Projects (no duplicates, capped at 10). The list survives a restart (stored in `%LOCALAPPDATA%\digiplot\settings.json`, i.e. AppData\Local\digiplot). Choosing a folder that no longer exists takes it off the list and shows an error.
- The Settings dialog sets the default Loupe factor and Always show, a default Project folder (Open image… then creates the Project there with no second folder dialog), marker size S/M/L (Points and crosses on the canvas and in the Loupe; the Overlay PNG is unchanged), and has a Clear recent list button. All of them persist across launches.
- Calibration run: in Calibrate mode with no Calibration points, four clicks place X1, X2, Y1, Y2 as pending crosses (not in the Project). Escape removes the last placed one. The panel then shows four value fields with focus on X1; Enter/Tab moves between them. Apply sets all four as one undo step. An invalid set shows an error and the run stays pending.
- Once Calibration points exist, a click on the image in Calibrate mode does nothing. Recalibrate starts a new run with the old values pre-filled, and the old crosses stay until Apply. Dragging a cross still moves that one point. Editing the value fields and pressing Apply changes the values only. The slot buttons and the Clear button are gone. A Project with 1–3 points shows "incomplete: Recalibrate".
- Navigate mode: clicking a Point selects it (any Dataset, which becomes active). Clicking a Calibration cross selects and highlights that slot. Clicking empty canvas deselects. Dragging always pans. Delete removes the selected Point, arrows nudge it, and nothing is ever added.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass. The new state logic (recent list, settings round-trip, the Calibration run, Navigate press and release) has unit tests in `state.rs` or a new module.

## Architecture & Approach

- **Settings + Recent Projects:** a new module in the `digiplot` crate (e.g. `settings.rs`) with a serde `Settings` struct (loupe factor, loupe always, default Project folder, marker size, recent list). It has pure functions for pushing a recent entry (dedupe, cap 10) and removing a missing one, and it loads and saves the file in the per-user config directory (`%LOCALAPPDATA%\digiplot`, i.e. AppData\Local\digiplot, on Windows; every persisted app state goes there, not AppData\Roaming). Missing or unreadable files fall back to defaults. App startup loads it; every change saves it.
- **Menu bar:** a Slint `MenuBar` on `AppWindow` with File/Edit/Help. Open Recent uses a `for` over a model of recent entries. Callbacks reuse the existing open, save, undo, redo and about paths, plus new `open-recent(index)`, `clear-recent()`, `open-settings()` and `quit()`. Settings is a dialog (a PopupWindow in `app.slint`) bound to app properties.
- **Calibration run:** `state::Calibrate` is reworked from a single slot plus pending point into a run: pending positions for X1..Y2 placed in order, four value texts, and whether the run is active. Its pure methods are place, step back (Escape), start a recalibration (pre-fill values) and build the four `CalibrationPoint`s for Apply. Apply calls `Calibration::set_point` four times inside one `edit` (one history step) and checks completeness, so an invalid set errors and stays pending. With no run active, Apply with values only rewrites the values at the current positions. Cross dragging (`Drag::MoveCross`) stays. The panel swaps the slot buttons and single field for four labelled value fields, Apply and Recalibrate.
- **Navigate selection:** `Drag::press` in Navigate mode hit-tests Points (any Dataset) and crosses. A hit gives `Action::SelectPoint` or `Action::SelectSlot` with a pan drag (never a move); empty canvas gives a click-or-pan drag, and its release gives `Action::Deselect`. The Delete and nudge paths already key on the selection, so they are enabled in Navigate mode too.
- **Marker size:** a factor read by the canvas and Loupe drawing in `app.slint` (Point radius, cross arm length) and by hit-testing if needed. The Overlay code in core is untouched.

## Assumptions & Trade-offs

- Pending Calibration run positions are not saved in the Project: closing or saving mid-run drops them. That keeps `digiplot-core` and `project.json` unchanged.
- Recalibrate always re-places all four points. To fix one point, the user drags its cross. There is no single-slot re-place anymore.
- An older Project with a partial Calibration (1–3 points) can only be completed through Recalibrate.
- Recent Projects tracks Project folders only, not source images.
- Marker size does not affect the Overlay, so the evidence PNGs stay identical across settings.
- Not doing: configurable recent count, themes, a separate settings window per Project, keyboard accelerators beyond the existing ones.

## Open Questions

- Whether Slint 1.19 renders a native Windows menu bar or its own: either is acceptable. The ticket checks it on Windows.
- What the exact S/M/L marker dimensions are: chosen during implementation, with M equal to today's size.

## Notes

- New glossary terms: **Calibration run**, **Recent Projects**.
- The Loupe side panel keeps changing the current factor and Always show. Settings holds the defaults applied at launch.
- Escape in Calibrate mode during a run removes the last placed cross. Escape's other uses (crop, selection) are unchanged otherwise.
