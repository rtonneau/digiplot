# Ticket 02: desktop-snap-options

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (from the repo root): no fmt diff, no clippy warnings, all test suites pass (digiplot 110, core 555, others green), including the new settings tests (`an_older_file_keeps_its_snap_and_gets_the_option_defaults`, defaults and round-trip extended). The Slint UI compiled (clippy build); not run by eye.

## Review Notes

- AC1: `snap_grid`/`snap_lines`/`snap_markers` in settings.rs with serde defaults (true/false/true); old file keeps `snap`; tests added.
- AC2: View toolbar has Grid, Lines, Markers checkboxes after the Snap toggle (disabled when Snap is off); Settings has the same under "Snap options". New `snap-option-set(option, on)` callback saves and applies at once.
- AC3: all four `SnapOptions::default()` in main.rs now use `App::snap_options()` (Calibration click/drag, Snap preview, Pick click, Point drag, Pick preview; the Loupe shares the preview).
- AC4: `SnapMark` in app.slint draws point kinds 3 (vertical line only), 4 (horizontal line only), 5 (cross with ring); used on canvas and in Loupe. Not checked visually.
- AC5: Snap tooltip and README "Using the app" updated; the Shortcuts entries were already updated in core by ticket 01.

**Parent (acceptance):**
- Base: 59ec833cb90771626c0acc728ad4f4751e772637. Pre-existing changes: only session state.
- Mode: delegated (gps-implementer, sonnet, medium). Review: the parent inspected the diff directly. The `risk` policy needs no independent reviewer: there is no security, migration or public API change, and the automated verification passed.
- Finding (parent, P2): the toolbar and Settings CheckBoxes used a one-way `checked: root.snap-*`. A click sets the CheckBox's own `checked` and breaks that binding, so the toolbar and the dialog drifted apart. Fixed by the parent in the one correction pass: `in-out property` plus `checked <=> root.snap-*`, the pattern the file already uses for `settings-loupe-always`.
- Parent verification after the fix: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` exit 0 (desktop 110 and core 555 passed); output in `.scratch/tests/2026-12-10__opt-in-snap-lines-markers/02-parent-verify.txt`.
- Gap: the app was not run, so the new Grid marker looks and the checkbox layout were not checked visually.
- Accepted: all Acceptance Criteria met, verification passes, no open findings.

## Blockers / Challenges

None

## Commits

- a28c400 feat(desktop): Grid, Lines, Markers Snap options on the toolbar and in Settings (ticket 02)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
