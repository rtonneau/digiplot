# Ticket 04: web-point-snap

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/ && (cd web && npm test)` (plus `npx tsc --noEmit` in `web/`): exit 0. Node: 22 pass, 0 fail (incl. the new Pick snap test). Vitest: 3 files, 19 tests pass. Output kept in `.scratch/tests/2026-12-09__extend-snapping-to-datapoint-markers/evidence/verify.log`. No Playwright check added (optional).

## Review Notes

Base commit a55268aaf2a1dad0e5d5c34a7d3e2315200ec2bb. Review rounds: 0.
- AC1: `crates/digiplot-wasm/src/lib.rs` adds `snapped_point_action` (via `editor::snap_point_action`), applied in `pointer_up` before `apply_action`. `scene()` shows the dragged Point at `editor::moving_point_snapped` in Pick mode and reports `snapPreview` in Pick (kind "marker" or "curve", via `editor::point_snap_preview`; drag preview from the snapped moving Point). Pick `modeHint` now returns core `PICK_HINT`.
- AC2: `web/src/canvas.ts` draws a square for "marker", a diamond for "curve", the circle for Calibration kinds; `wasm.ts` types the kinds; `main.ts` Snap tooltip mentions Points. Help already lists core `SHORTCUT_HELP`; `shortcuts.ts` unchanged.
- AC3: new node test in `binding.test.mjs` with a generated PNG (red disk): hover preview kind "marker" on the centre, Pick click lands on it, Alt click and Snap off place freely, a drag is shown and dropped on the centre.
- AC4: all commands pass.

- Parent acceptance: re-ran node tests (22/22), Vitest (19/19), clippy -D warnings and fmt (clean). Ticket review policy `risk`: front-end wiring over the ticket-02 API, no security/migration/persisted state, automated verification seen passing, so no independent reviewer; diff inspected by the parent. Playwright not run (optional, not in the Verification Step); preview shapes not looked at in a browser. Accepted. Model: sonnet (requested medium).

## Blockers / Challenges

The first `npm ci` left a truncated rolldown native binding (Vitest "not a valid Win32 application"); removed that package directory and re-ran `npm ci`. In the node test, `pointerDown`'s last argument is pan, not Alt (a first draft passed Alt there and the click became a pan).

## Commits

- f285104 feat(web): Pick clicks, Point drags and hover snap preview in the web app (ticket 04)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
