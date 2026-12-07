# Ticket 03: settings-dialog

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: all pass (digiplot 61 tests, core 87, doc 1 passed). New tests: `marker_size_maps_to_the_scale_factor` (settings.rs), `hit_radius_follows_the_marker_scale` (state.rs). digiplot-core untouched.

## Review Notes

Parent: base 79944d49677d5a38644e77d1b466a1a42b5483ec; pre-existing changes: only gps session state under .work/. Recovery passes used: 0.

Review rounds: 0 (implementer self-check only). Checked by reading the code, not by running the GUI:
- Settings dialog is a `PopupWindow` (`close-policy: no-auto-close`, closed by its Close button) opened from File > Settings...; it has Loupe magnification, Always show, default folder (Choose.../Clear), marker size S/M/L, Clear recent list, Close.
- Each change calls `save_settings()`; Loupe defaults also set the current `loupe_factor`/`loupe_always`; side panel callbacks unchanged.
- Open image: uses the default folder if it is a directory, otherwise status message plus the old folder dialog (the message is replaced by "Created ..." if the user goes on).
- Marker scale: `k` factor on PointMark/CrossMark (sizes, ring, tag, font) for canvas and Loupe; M = 1.0 is identical to before. Hit radius = `HIT_RADIUS * scale` via `Scene.marker_scale` and a new `scale` parameter on `hit_point`/`hit_cross`.
- Not verified visually: dialog layout and marker look at S/L.

Parent acceptance: independent review skipped. The change is app-local (settings dialog, Open image… folder fallback, marker scale threaded through hit tests); the parent read the main.rs diff and the state.rs hit-test changes (scale factor only, M = 1.0 unchanged), and found no actionable issue. digiplot-core untouched, so the Overlay is unchanged. Implementer model: sonnet (requested medium).

## Blockers / Challenges

Slint rejected a callback named like an existing property (`settings-loupe-factor`); renamed the callbacks to `set-default-loupe-*`. Otherwise none.

## Commits

- c97a7c8 feat(ui): Settings dialog with Loupe defaults, default Project folder and marker size (ticket 03)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
