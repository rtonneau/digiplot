# Ticket 05: navigate-select

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` and `cargo build`: all pass (67 + 87 tests, including new `navigate_selects_and_never_adds`; `navigate_and_crop_presses` updated for the empty-canvas press now being a Click). The GUI could not be clicked; behaviour is covered by unit tests on `Drag::press`/`moved`/`release` only.

## Review Notes

Parent: base a36d7baa96c931869612169b5497928b3d4dc0fd; pre-existing changes: only gps session state under .work/. Recovery passes used: 0.

Checked against the criteria: Navigate press on a Point -> SelectPoint + pan drag (active Dataset preferred via hit_point); press on a cross -> SelectSlot + pan drag, mode stays Navigate (select_slot no longer switches mode from Navigate); empty press is a Drag::Click that releases as new Action::Deselect (clears Point and slot), or turns into a pan on move; delete_selected and nudge work in Navigate (nudge moves the selected slot when one is selected); Esc also clears a slot; Point and slot selection are mutually exclusive; hint text and README Navigate bullet updated; cursor untouched (already default arrow in Navigate); slot highlight in the Calibration panel also shows in Navigate. app.slint needed no change.

Parent acceptance: independent review skipped. The change is localized to Navigate-mode press/release in state.rs and its handlers in main.rs; the parent read the full diff (no move drag in Navigate, Deselect only from a Navigate click, select_slot no longer switches the mode from Navigate, nudge of a slot is gated on a selected slot) and found it matches every criterion. Parent fix: rewrapped an over-long doc comment on `nudge`. Parent re-ran fmt/clippy/test/build: all pass (67 + 87 + 1; evidence/05-verify-parent.txt). Not checked by hand in the GUI. Implementer: sonnet (requested medium).

## Blockers / Challenges

None (one borrow-checker fix in the new test).

## Commits

- 571298f feat(ui): Navigate mode selects Points and crosses, never adds (ticket 05)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
