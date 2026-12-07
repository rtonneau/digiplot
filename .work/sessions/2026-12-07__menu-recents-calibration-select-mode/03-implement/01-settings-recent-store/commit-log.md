# Ticket 01: settings-recent-store

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: all pass. digiplot: 59 tests (10 new `settings::tests`), digiplot-core: 87, doctests ok. No warnings.

## Review Notes

Parent: base 36e9412ec4949ae44b214c33f86b9ea07dc7331b; pre-existing changes: only gps session state under .work/ (owned by the scripts). Recovery passes used: 0.

Checked each criterion: Settings struct and defaults (tested); push/remove pure fns with lexical normalisation (case-insensitive on Windows), cap 10; load/save take the dir, missing/garbage/unknown fields give defaults, save creates the dir (tested); `main` loads from `settings::config_dir()` (`%LOCALAPPDATA%\digiplot` on Windows, else XDG/~/.config, env vars only) and applies Loupe factor (validated against LOUPE_FACTORS) and Always show; `App::remember_folder` pushes and saves on every successful `load` (open and create). A failed save shows a status error. Loupe changes in the session are not persisted (the Settings dialog is a later ticket). Added serde, serde_json deps and tempfile dev-dep to digiplot (Cargo.lock updated). `remove_recent` has `#[allow(dead_code)]` (unused until the menu ticket); marker_size needed none. Not run interactively in the GUI.

Parent acceptance: independent review skipped. The change is localized (new app-local settings file, no Project/Export/migration impact), and the parent read the full diff. Parent fix: `default_folder` doc comment corrected to its agreed meaning (where Open image… creates Projects). Parent re-ran fmt/clippy/test: all pass (59 + 87). Implementer model: sonnet (requested medium). All Acceptance Criteria met.

## Blockers / Challenges

None

## Commits

- c34b356 feat(app): per-user settings store and Recent Projects (ticket 01)

## Time Spent

2m (ticket-start.js to ticket-complete.js)
