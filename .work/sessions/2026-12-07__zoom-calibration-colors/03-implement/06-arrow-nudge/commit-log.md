# Ticket 06: arrow-nudge

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: all green (49 digiplot + 87 digiplot-core unit tests + integration/doc tests; 0 failed). GUI not run (no display access); the interactive check (arrows nudge, one Ctrl+Z undoes the run) is left to the parent.

## Review Notes

Parent: base bd141e268b5bb007747565037b538c78a64e57ce; pre-existing changes: only gps session state under .work/ (parent-owned).

- History: `edit_merged(key, f)`, `end_run()`; `edit`, `undo`, `redo`, `reset` end the run; refused/no-op merged edits keep it. 5 new tests in history.rs. The run key is `#[serde(skip)]`.
- Slint: arrows (Key.LeftArrow etc., U+F700..F703 per i-slint-common 1.19.1, no Ctrl/Alt/Meta) call new `canvas-nudge(dx, dy, shift)` from the canvas FocusScope only, so text fields keep their arrows.
- state.rs `nudge_delta(dx, dy, shift, zoom)` (tested): 1 or 10 screen px / zoom. main.rs `App::nudge`: Calibrate mode with a set current slot (no pending click) uses `set_point` with value kept; otherwise the selected Point uses `move_point`. Refusals go to the status line as `Refused: ...`. Nothing selected: no-op.
- Run ends on selection changes: any canvas press, set_mode, select_slot, select_dataset, select_point (list), Escape; the key also embeds the target.

Parent review (fresh reviewer, sonnet/medium, base bd141e2): no findings. Undo-stack merge, redo clearing, refused presses and run boundaries were all checked. Gap closed: the parent re-ran fmt && clippy && test, exit 0 (evidence/ticket06-verify-parent.txt). Remaining gap: the GUI was not exercised, and App::nudge branching has no unit test. Accepted.

## Blockers / Challenges

None. Gap: GUI behaviour unverified here.

## Commits

- 94d23e1 feat(ui): arrow-key nudge with merged undo runs (ticket 06)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
