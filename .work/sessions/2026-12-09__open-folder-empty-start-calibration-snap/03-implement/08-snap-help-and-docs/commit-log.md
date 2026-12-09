# Ticket 08: snap-help-and-docs

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (output kept in .scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/verify08.txt): fmt and clippy clean; all workspace tests pass (200 + 367 + 28 + 6 + 1 passed, 0 failed), including the new `shortcut_help_lists_every_command` and `calibrate_hints_mention_snap_and_alt`. The Help > Shortcuts dialog was not opened in a running window (build only); layout is unchecked visually.

## Review Notes

Base commit a5e0a743827f989913e524c0f925f5ff5cd3431c. Review rounds: 0 so far.
- AC1: `state::SHORTCUT_HELP` (17 lines, `ShortcutHelp` with an optional `Command`), shown by a Help > Shortcuts PopupWindow in app.slint following the About pattern, rows set from main.rs (`ShortcutItem` model). The test probes `state::shortcut` for every Command (exhaustive match forces new variants into the test) and checks each is in the list, plus wheel, Esc, arrows, Alt.
- AC2: `state::CALIBRATE_HINT` (status line on entering Calibrate and the hint under the canvas, via `mode_hint`) and `state::CALIBRATE_PANEL_HINT`, appended to the Calibration panel prompt while a run is active and once four points are set. Test: both mention "Snap" and "Alt".
- AC3: README "Using the app" got Snap, Export panel folder buttons and Export to..., Help > Shortcuts, and the Reopen last tabs at start setting. The stale "asks where to create its Project folder" line was not touched. README keeps CRLF.
- `ShortcutHelp::command` carries `cfg_attr(not(test), allow(dead_code))` since only the test reads it.

## Blockers / Challenges

None

## Commits

- b13a68e docs: Help > Shortcuts, Snap and Alt hints, README for the new features (ticket 08)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
