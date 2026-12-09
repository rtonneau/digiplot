# Ticket 01: reopen-tabs-setting

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot` -> exit 0; fmt and clippy clean; digiplot tests: 185 passed, 0 failed, including the five new `reopen_` tests. Output kept in `.scratch/tests/2026-12-09__open-folder-empty-start-calibration-snap/evidence/verify.txt`.

## Review Notes

Base commit: caecfcac4d75dbfab1f994e0bf22c5edde5b05d6. Review rounds: 0.
- `Settings.reopen_tabs` (default false, serde default so old files load false), `Settings::tabs_to_reopen`, used by `Ctx::start_tabs`; with it off, `restore(&[], None, ..)` is called (no "Reopened" message since no Project tab).
- `persist_tabs` / `set_open_tabs` unchanged (tracking independent of the setting); tested.
- File > Settings checkbox "Reopen last tabs at start" (`settings-reopen-tabs`, `set-reopen-tabs` callback, `App::set_reopen_tabs` saves). Quit/Drafts code untouched.
- Tests: reopen_defaults_to_off, reopen_an_old_file_without_it_loads_with_it_off, reopen_round_trips_through_save_and_load, reopen_helper_gives_the_saved_tabs_only_when_on, reopen_tabs_are_still_tracked_while_it_is_off; updated defaults_match_todays_behaviour and json_round_trip.
- Gap: the checkbox was not seen in a running window (dialog layout not visually checked).

## Blockers / Challenges

None

## Commits

- b218551 feat: opt-in 'Reopen last tabs at start' setting, empty start by default (ticket 01)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
