# Ticket 01: core-pick-colour-match

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] With Snap on and Alt not held, a Pick click snaps to a Marker symbol (Markers on), else to a curve (Lines on), of the active Dataset colour. Otherwise it is refused: no Point is added and no undo step is recorded.
- [ ] A refusal carries a reason. The reasons are: no match near the click; Markers and Lines both off; the active Dataset has no colour.
- [ ] Core maps each reason to one status text, ending "or hold Alt to place freely". Desktop and web show it as an error/status line.
- [ ] Snap off, or Alt held, adds the Point at the clicked position as before.
- [ ] Grid is never tried for Points. Calibration snapping (clicks and cross drags) is unchanged.
- [ ] `MovePoint` is never snapped: the Point lands exactly where it is dropped, and `moving_point_snapped` reports no snap during a drag (no square or line preview).
- [ ] The click preview (`point_snap_preview`) still shows Marker or curve snaps and never a Grid one.
- [ ] `PICK_HINT`, the docs on `snap_point`/`snap_point_action`, and the desktop Grid tooltip and Settings text say Grid is for Calibration only and describe the new rules.
- [ ] Core unit tests cover every rule above. Existing desktop, binding and node tests are updated to match.

**Files to Touch:**
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/ui/app.slint`
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-wasm/tests-node/binding.test.mjs`
- `web/src/main.ts`
- `web/e2e/calibrate-and-pick.spec.ts`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
No fmt diff, no clippy warnings, and every test passes. That includes new core tests for these cases: refused click on a blank area, refused click on a far colour, refused click with both options off, refused click with no colour, Alt places freely, Snap off places freely, Grid ignored for Points, drag unsnapped.

**Notes:**

- Keep the decision in core. One option is a new resolver that returns `Result<(f64, f64), PickRefusal>` (or an `Action::PickRefused { reason }`) that `snap_point_action` uses for `AddPoint`. `MovePoint` then passes through unchanged.
- `snap_point` with Grid stays available where the Calibration side needs it (`snap_to_line`).
- Check `crates/digiplot/src/state.rs` for re-exports of the editor helpers.
- In the web app, the refusal must reach `editor.status()` as an error, so `saySource()` shows it.
- The web toolbar's Snap and Grid tooltips in `web/src/main.ts` should be updated to "Grid: Calibration only". Moving the Markers and Lines boxes is ticket 2.
- Rebuild the wasm package (`scripts/build-wasm.sh`) before `node --test` in `crates/digiplot-wasm/tests-node`, and before the Playwright e2e.
- The e2e pick steps must click on pixels of the Dataset colour, or hold Alt.
