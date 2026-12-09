# Ticket 03: desktop-point-snap

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] In Pick mode, a click adds the Point at the snapped position; a Point drag shows the snapped position while moving and lands there on release; Alt held places freely; Snap off places freely.
- [ ] Hover in Pick mode shows the snap preview marker on the canvas and in the Loupe, visibly different for a Marker symbol centre and a curve, driven by a new kind property (int/enum) rather than reusing the `snap-crossing` bool, so the Calibration preview is unchanged.
- [ ] A unit test in `main.rs` covers the Pick-mode path (click snapped; Alt and Snap off place freely), next to the existing Calibration snap tests; a manual check on a scatter figure (or a synthetic one) is recorded in the commit log.
- [ ] Snap toggle tooltip and the status line / Pick hint mention Points; README "Using the app" describes Point snap.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.

**Files to Touch:**
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`
- `README.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All three succeed with no warnings or failures.

**Notes:**

Existing wiring: `snapped_calibration`, `snap_preview`, `ui.set_snap_visible/x/y/crossing` (main.rs ~515-561, ~2924), `Action::AddPoint`/`MovePoint` (~844), `drag.moving_point()` (~2413); Slint `snap-crossing` properties on canvas and Loupe (app.slint ~268, ~436, ~598, ~915, ~1544). `hover_alt` / `alt` state already exist. Also try it on a real scatter figure if one is at hand.
