# Ticket 04: calibration-run

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`, then `cargo build`: all pass (exit 0). digiplot: 66 tests passed (including the new Calibration run tests and the existing cross-drag test); digiplot-core: 87 + 1 integration test passed. Full output: `.scratch/tests/2026-12-07__menu-recents-calibration-select-mode/evidence/04-verify.txt`. The GUI could not be clicked from here, so the Slint panel (focus jump to X1 after the 4th click, Enter/Tab order, Apply/Recalibrate buttons) is compiled and wired but not exercised by hand.

## Review Notes

Parent: base f28a0009924f19ba71bb8e03e551152353cb0842; pre-existing changes: only gps session state under .work/. Recovery passes used: 0.

Checked against the Acceptance Criteria:
- `state::Calibrate` is now `{ slot (selected cross, for nudge/ticket 05), run, pending: Vec<(f64,f64)> (max 4, X1..Y2 order), values: [String;4] }` with start / recalibrate / cancel_run / place / step_back / after_history / can_apply / apply / applied. Unit tests: place order, fifth click refused, step back, Apply builds four points in one History edit (one undo), Recalibrate pre-fill with old points kept, values-only Apply (also with a value swap and a partial Calibration refused), invalid Apply (bad/empty/non-finite value, X1=X2, Y1=Y2, log <= 0, same pixel) keeps run and Calibration, undo/redo drops pending.
- Apply is built on a clone (`Calibrate::apply`, all four points cleared then set in order) and only then assigned in one `edit`, so a failing set_point leaves the Project untouched; this also makes a value swap or a Recalibrate with a shared value possible.
- main.rs: Escape takes back the last pending cross; with none left it ends a Recalibrate run (the first run has nothing to go back to). Undo/redo drops pending (only in Calibrate mode). Clicks with points and no run only show a hint; Drag::MoveCross and arrow nudge of a selected cross unchanged (nudge is off during a run). Pressing a cross outside a run still selects its slot (`select_slot`) for ticket 05. After the 4th click `focus_cal_value` is set; Apply success returns the keyboard to the canvas.
- app.slint: slot buttons, Clear, single value field and Set removed; four `CalRow`s (X1..Y2 with value field and position text), Apply and Recalibrate buttons; Enter moves X1->X2->Y1->Y2 and Enter on Y2 applies; Tab uses the normal focus order. Status/prompt/mode hint reworded; status for 1-3 points reads "Calibration incomplete: Recalibrate (missing ...)".
- Core and Export untouched (docs/literarthur-interface.md: the Export keeps the four axis points with values; CalibrationPoint always has a value).
Deviations to note: `Scene::placing` is true for the whole run (also with four pending), not only with fewer than four, so a press on an old cross during the value-typing phase cannot start a drag-edit of the Project; the fifth click still does nothing (status hint). Value fields also work in Navigate/Pick mode when all four points exist (values-only Apply is mode-independent). `slot_text` now shows only the position (value lives in the field).

Independent review (fresh reviewer, opus/high, base f28a000):
- Round 1: P2 `app.slint` CalRow: Esc unreachable while a value field has focus (contradicts the "Esc takes the last one back" texts). P3 `placing` true for the whole run (deviation from ticket note). P3 `force_cal_values` overwrites unapplied typed values on mode change/undo. P3 README.md:32 still describes slot buttons. Gap: verification evidence timing, manual GUI.
- Dispositions: P2 fixed by parent; README fixed by parent (Calibrate bullet, plus File menu/Open Recent/Settings bullet); placing-for-whole-run accepted (prevents drag-editing old crosses while typing the new run's values); value overwrite accepted as intended. Correction pass 1 of 1 (inline, parent).
- Round 2 (on the correction): P2 the wrapper FocusScope added Tab stops; P2 row height may collapse; P3 focus after Esc. All fixed: `focus-on-tab-navigation: false`, min/preferred height from the LineEdit, `canvas.take-focus()` after Esc.
- Round 3: REVIEWED, no findings.
Parent verification on the final tree: fmt, clippy -D warnings, test (66 + 87 + 1), build all pass (evidence/04-verify-parent2.txt plus final fmt/clippy rerun).
Acceptance: all criteria met in code and unit tests. Remaining gap, not blocking: the panel's Tab order, row layout and Esc-from-field are not checked by hand (no GUI here). Implementer: opus (requested heavy/high).

## Blockers / Challenges

None. Not verified by hand: the GUI behaviour (focus order, Tab traversal, button enablement) because the GUI cannot be clicked in this environment.

## Commits

- a00839b feat(ui): Calibration run with four clicks, one Apply and Recalibrate (ticket 04)

## Time Spent

18m (ticket-start.js to ticket-complete.js)
