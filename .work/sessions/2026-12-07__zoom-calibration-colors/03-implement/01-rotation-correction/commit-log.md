# Ticket 01: rotation-correction

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: exit 0, no clippy warnings. digiplot: 36 passed; digiplot-core: 68 passed (new rotation tests in `calibration.rs`, new `export_no_rotation_follows_the_setting` in `export.rs`), 1 integration test passed, 1 ignored (`literarthur_imports_the_fixture`, needs the literarthur binary, as before). Output kept in `.scratch/tests/2026-12-07__zoom-calibration-colors/evidence/ticket01-verify.txt`.

## Review Notes

Parent: base 32fa49a62ff81f91be9179765de7c6454cf7abb8; pre-existing changes: only gps session state under .work/ (parent-owned).

- `rotation_correction: bool` (`#[serde(default)]`) on `Calibration`; test removes the key from serialized JSON and loads it as false.
- `set_rotation_correction(bool)` refuses (unchanged) a change that makes a usable complete Calibration unusable (parallel axes on; an axis whose two points share a pixel coordinate off), and turning on with an X or Y pair at one 2D pixel. New `CalibrationError::ParallelAxes` with a clear message (relative determinant threshold 1e-12).
- On path is a separate `Oblique` mapping chosen in `axes()` (now returns a `Mapping` enum); the off path is the unchanged `Axis` code. Decomposition per the ticket; `to_pixel` is the inverse. Tests: 3 degree rotation on all four linear/log combinations (Calibration points and 5 known points within 1e-9 relative), round trip, skewed plot round trip, unrotated on == off.
- `set_point` with it on refuses the same 2D pixel (only along-axis pixel off, as today) and, beyond the ticket text, a point that makes a complete Calibration's axes exactly parallel (only the ParallelAxes error is raised from there).
- Export writes `"noRotation": !rotation_correction`; test for both values. Existing Export tests untouched.
- UI: "Correct rotation" checkbox under the log10 checkboxes, via `cal-rotation` callback and `App::set_rotation_correction` through `edit()` (undoable; refusal shows "Refused: <message>" in the status line, checkbox re-synced from the Project). Module doc comment updated.
- Not run: the UI was not launched; the literarthur check (ignored test) needs the literarthur binary.

Parent review round 1 (fresh reviewer, base 32fa49a, opus/high): 2 findings, both P3.
- P3 calibration.rs:61, ParallelAxes message had a run of spaces → fixed by the parent (one correction pass): message joined; test now compares the full text.
- P3 calibration.rs:181, turning Rotation correction off on an incomplete Calibration could leave a pair sharing its axis pixel, and set_point then completed it unusable → fixed by the parent: off is refused whenever a set pair shares its pixel coordinate along its axis; test extended.
- Gaps: the UI was not launched (checkbox checked by code reading); the ignored literarthur test needs its binary. Parent re-ran fmt + clippy + test: exit 0 (evidence/ticket01-verify-parent.txt).
Re-review (fresh reviewer, opus/high, base 32fa49a): no findings; both P3 resolved. The parent ran the chained fmt && clippy && test, exit 0.
Accepted: all acceptance criteria met; verification credible; UI checkbox checked by code review only (not launched). Implementer requested opus/high.

## Blockers / Challenges

None

## Commits

- 1bb7b75 feat(core): opt-in rotation correction for the calibration (ticket 01)

## Time Spent

9m (ticket-start.js to ticket-complete.js)
