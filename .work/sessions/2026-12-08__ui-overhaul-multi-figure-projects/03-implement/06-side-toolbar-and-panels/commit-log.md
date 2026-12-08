# Ticket 06: side-toolbar-and-panels

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot`: fmt and clippy silent; `test result: ok. 125 passed; 0 failed` (digiplot), including `side_panel_starts_on_calibration`, `side_panel_opens_from_collapsed`, `side_panel_switches_to_another_item`, `side_panel_collapses_on_a_click_of_the_active_item`, `side_panel_indexes_follow_the_toolbar_order`, `export_all_message_lists_what_was_written_and_what_was_skipped`, and the settings tests `an_old_file_with_the_metadata_toggle_still_loads` and `the_csv_layout_round_trips_and_maps_to_core`.

Also: full `cargo test` ok (125 + 304 + 22 + 5 passed, 0 failed); `cargo build -p digiplot` compiles. The app starts and stays alive (4 s smoke run with an empty settings dir). Output kept in `.scratch/tests/2026-12-08__ui-overhaul-multi-figure-projects/evidence/ticket06-verify.txt` and `ticket06-cargo-test.txt`.

Not verified here: the layout itself. Screen capture of the Slint window returned the desktop / a blank frame (GPU surface), so the toolbar, panels, tooltips and the glyphs were not seen; the reviewer's run on a v1 Project covers it.

## Review Notes

- Toolbar: five items (Project, Calibration, Datasets, Metadata, Export) in a 64 px column at the right edge, glyph over name, with a hover tooltip to the left of each. Calibration is the startup panel (`SidePanel::STARTUP`).
- Collapse/switch: pure `side_panel_after_click` and `SidePanel` in `state.rs` (unit-tested); `App.side_panel` is per window (not in `Tab`), pushed as the `side-panel` property (-1 collapsed, the panel column width goes to 0 so the canvas widens).
- Panels: all five stay instantiated and only the selected one is `visible` (so typed text is kept and `focus-cal-value` can still reach the X1 field by id). Calibration, Datasets (dataset list, Auto-trace, zones, colour, point list) and Metadata contents are moved unchanged with their callbacks; the `commit-fields` and FieldRow tests still pass. The 4th Calibration click also opens the Calibration panel so the value field can take the focus.
- Export panel: Export JSON, Export Overlay, Export CSV with a Long/WPD choice (saved as `csv_layout` in Settings), Export all… (folder dialog starting in the Project folder; the status line lists the files written and the Figures skipped with the reason; shown as an error if nothing was written), plus the existing digitise command and Copy command. Export CSV writes `<export name>.csv` in the Figure's folder from core `export_csv`; Export all calls core `export_all` on the in-memory Project (unsaved edits included).
- View menu removed entirely (its only item was Metadata); `show_metadata` removed from `Settings`, an old file with it loads (unknown field ignored, dropped at the next save).
- Project panel: placeholder holding the Folder and Image rows that were in "Project and export", plus a line saying more is coming.
- Choices to confirm: the mode hint (bottom of the old right column) now sits under the panel and is hidden while the panel is collapsed; the status line still shows it on a mode change. Toolbar glyphs are plain Unicode (▣ ✛ ◉ ⓘ ⇩) with the name under each, so a missing glyph cannot hide an item.
- Files touched: `ui/app.slint`, `src/main.rs`, `src/state.rs`, `src/settings.rs` only.


**Parent review (base 2c26803a853f14aa6cd4dfcaa823de0fb9ba5519):** independent gps-reviewer (opus, high): no P0–P2. Two P3s:
- Mode hint lost the VerticalBox padding: fixed by the parent inline (wrapped in VerticalBox).
- Toolbar items have no keyboard/accessibility properties: not required by the ticket; left as is.

The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted, with a known gap: the layout has never been seen on screen. The parent's window capture from this session also returned the desktop. The ticket's manual run (switch panels, calibrate with the 4th-click X1 focus, trace, Export JSON/CSV/Overlay/Export all, canvas keys after a toolbar click) is left for the user and flagged in the final report.

## Blockers / Challenges

No blocker. The GUI could not be screenshotted in this session (see Local Test Result), so the visual result is untested by me. Slint `visible` on a layout is not relied on: each panel is a Rectangle wrapping its VerticalBox.

## Commits

- c1afca4 feat: right vertical toolbar with one panel at a time, Export panel with CSV and Export all (ticket 06)

## Time Spent

12m (ticket-start.js to ticket-complete.js)
