# Ticket 02: zone-drag-modifiers

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step pieces:
- `cargo test -p digiplot-core zone`: 16 passed, incl. the new `zone_drag_modifiers_override_the_chosen_brush_for_that_drag_only`.
- `cargo test -p digiplot`: 124 passed, incl. the new `ctrl_and_shift_at_the_drag_start_pick_the_zone_brush_for_that_drag_only`.
- `bash scripts/build-wasm.sh`: ok. `node --test crates/digiplot-wasm/tests-node/`: 27 pass. `npm test` (Vitest): 32 pass. `npx tsc --noEmit`: clean.
- `npx playwright test` (whole suite, 3 browsers + perf): 83 passed, 2 skipped; new spec "in Zone mode Ctrl + drag paints exclude and Shift + drag erases, for that drag only" passes on chromium, firefox, webkit (`.scratch/tests/2026-12-10__web-toolbar-refactor-marker-fix/evidence/02-playwright.txt`).
- Project gate: `cargo fmt --check` ok, `cargo clippy --all-targets -- -D warnings` clean, `cargo test` all ok (`evidence/02-cargo-test.txt`).

## Review Notes
Parent: base d7f9c7eaa301f9995131dc1aeba712ba1945456b; pre-existing changes: only gps session state, owned by the scripts. Mode: delegate.

Design: `Brush::for_drag(ctrl, shift)` in core (Shift erase wins over Ctrl exclude, else the chosen brush); callers build `Scene.brush` with it, so `Drag::press` and every other mode are unchanged. The Slint `drag-start` callback and the web `pointerDown` carry ctrl and shift; the web shape drag captures them at pointer-down and passes them to `addZoneShape`. The desktop has no rectangle or circle shapes, so AC2 on desktop is the brush stroke.
- AC1/AC5: core test covers (ctrl, shift) in all four combinations through `Drag::press`, and that the chosen brush is unchanged; Playwright covers the browser path (stroke, rectangle, plain drag after).
- AC3: two lines added to `SHORTCUT_HELP` (17 -> 19); the web Help and the desktop dialog read that array. The test checks both keys are listed.
- AC4: the hint line is in the web panel (`zone-hint`, tested) and in the desktop Trace zone panel (Slint `Hint`).
- AC6: `canvas.ts` already prevents the context menu; untouched.
- AC7: `App::drag_start` split into a window-free `begin_drag` (returns the Action) plus `apply`; the test calls `begin_drag` with each modifier pair, then `paint_zone` and reads the stamp mode from the project.
- Changed `pointerDown` and `addZoneShape` wasm signatures (extra ctrl, shift booleans); `#[allow(clippy::too_many_arguments)]` on `add_zone_shape`. The node tests call `pointerDown` with 4 arguments; the missing booleans read as false.
- Not checked by hand: the Ctrl and Shift press on a real Slint window (the Slint modifiers `control` and `shift` are wired but only the Rust side is tested); Cmd on a Mac (web: `metaKey` is passed; desktop: Slint reports Cmd as `control` on macOS).


Parent acceptance (review policy risk: no public API/security, automated verification reported passing): no independent reviewer; parent inspected the diff (Brush::for_drag, press callers, canvas.ts modifier capture, help lines). Criteria met. Known gap: real desktop Ctrl/Shift on a Slint window and Cmd on macOS untested by hand; desktop has no rect/circle shapes so AC2 desktop = brush stroke.

## Blockers / Challenges

None

## Commits

- e3a15d6 feat: Ctrl+drag excludes and Shift+drag erases in Zone mode (ticket 02)

## Time Spent

9m (ticket-start.js to ticket-complete.js)
