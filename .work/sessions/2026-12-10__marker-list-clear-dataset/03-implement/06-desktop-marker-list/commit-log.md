# Ticket 06: desktop-marker-list

**Status:** ✅ Done

## Local Test Result

Ran `cargo test -p digiplot && cargo clippy --all-targets -- -D warnings && cargo fmt --check` (output kept in `.scratch/tests/2026-12-10__marker-list-clear-dataset/evidence/06-verification.txt`): `test result: ok. 123 passed; 0 failed` for the digiplot crate, clippy finished with no warnings, `cargo fmt --check` clean, exit 0. `cargo test --workspace` also passes (601 core tests, MCP stdio tests, and the rest).

New tests: `state.rs` (Markers table rows from a Figure with and without a Calibration, the row selection and its Ctrl+click toggle, the Add-as-Points rule `markers_to_add` and its label, the canvas squares, centring the view on a marker) and `main.rs` (App level, no window: Detect is one undo step that dirties a saved Tab, a box adds a boxed marker or selects the one inside, Add as Points with selected rows and with none selected, Remove of selected rows and re-Detect not bringing a removed one back, row click pans and Ctrl+click toggles, a Marker-mode press/drag/release through `Drag`/`Scene` into the same methods `apply` calls).

Not run (no window can be driven here): the manual check on the user's draft image (Detect lists the open circles, a boxed missed ring is added, Pick snaps onto the listed rings), and how the new Slint widgets look and behave (toggle buttons, Markers table with scrolling, square marks and the selected frame on the canvas and in the Loupe, the box rubber band, Ctrl+click on a row).


## Review Notes

Parent: base bc47ef7e89c3111211ee4e327af3280da5e93e3e; working tree clean before the ticket; recovery passes used: 0.

Checked against the Acceptance Criteria:
- Toggle and table: `app.slint` has a Points | Markers toggle above the table (Markers disabled with no Dataset); the Markers view lists #, x, y (data values when calibrated, a dash otherwise), detected or boxed, with Detect, an Add button labelled by the rule it applies ("Add all N as Points" / "Add K selected as Points") and Remove. Rows come from `state::marker_rows`.
- Row click: `select_marker_row` selects the row and centres the view on the marker at the same zoom (`state::centre_on`, tested); Ctrl+click toggles a row, so "selected rows" can be several. Selected markers get a framed square on the canvas and in the Loupe.
- Canvas squares: `ListedSquare` in the Dataset colour for every Dataset's list, the active Dataset's on top, under the Points.
- Marker button and mode: the mode bar's Marker button enters `Mode::Marker` (and shows the Markers table). `apply` now handles `AddMarker` (through `Operation::AddMarker` with the loaded image: a new boxed marker is selected, or the marker already inside the box is selected, no undo step) and `SelectMarker`. The box in progress is drawn with the Crop rubber band (`Drag::marker_box`).
- Undo and dirty: every change goes through `apply_with_image` on the History, so Undo/Redo and the dirty mark follow; the marker selection is cleared on undo, redo, Figure switch and agent edits since indices may shift.
- Design choices to confirm: Remove with several rows selected removes them last first, one undo step each (the History has no way to group Operations); the table shows 1-based numbers like the Points table, while core messages and the MCP use 0-based indices, so the App writes its own status lines for add, select and remove (Detect and Add as Points show the core message).
- Line endings: the working files are CRLF; I kept them CRLF.


Parent acceptance: ticket review policy `risk` (UI only: no security, migration or public-API change; verification seen passing), so assessed directly. Re-ran full `cargo test` (all ok) and clippy -D warnings (clean). fmt --check is clean on the ticket files; the only diff is the parent's untracked probe example, which is not part of the ticket. Real-image check of the behaviour behind the UI, through core on the user's draft at ΔE 15: Detect lists 10 markers in about 100 ms; Pick snap near the ring at (484.4, 299.6) lands on it; boxing a missed ring adds it. Follow-ups noted for the session (not this ticket): Detect misses faint rings at ΔE 15 (15 found at ΔE 20, 16 at ΔE 25), and a boxed faint ring's centroid is about 2.5 px off. The Slint widgets' look was not checked in a window. Accepted.

## Blockers / Challenges

None. A test first failed on a wrong expected number format and on assuming a clean Tab before the first edit (the harness already adds a Dataset); both were test mistakes and are fixed. Clippy's type-complexity lint on a test helper was fixed with a type alias.

## Commits

- 03d21c7 feat: desktop Markers view, Marker mode and canvas markers (ticket 06)

## Time Spent

18m (ticket-start.js to ticket-complete.js)
