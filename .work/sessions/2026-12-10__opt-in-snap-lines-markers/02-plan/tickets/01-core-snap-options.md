# Ticket 01: core-snap-options

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `digiplot-core` exports `SnapOptions { grid, lines, markers }` with `Default` = Grid on, Lines off, Markers on.
- [ ] `point_snap::snap_point` takes which of Markers and Lines to try. With Markers off, it never returns `MarkerSymbol`. With Lines off, it never returns `Curve`.
- [ ] With Lines on, matching pixels inside a detected Marker symbol body (filled body grown by the regrow margin) are skipped by the curve search, whether or not Markers is on. A click on an empty circle's rim with only Lines on does not snap. A click on the connecting line outside the symbol does.
- [ ] Pick-mode editor functions (`snap_point`, `snap_dataset_point`, `point_snap_preview`, `snap_point_action`, `moving_point_snapped`) take `SnapOptions` and try Markers, then Lines, then Grid. Grid goes through `snap_to_line` with `SNAP_RADIUS / zoom`: a vertical line moves x, a horizontal one moves y, a crossing moves both. Grid needs an active Dataset but no colour.
- [ ] The Point snap result kind can express the Grid results (vertical, horizontal, crossing) as well as MarkerSymbol and Curve.
- [ ] `snap_calibration` and `snap_preview` snap only when Snap and Grid are both on.
- [ ] `PICK_HINT`, `CALIBRATE_HINT` and the Snap help entries in core describe the Snap options.
- [ ] The desktop (`crates/digiplot`) and wasm (`crates/digiplot-wasm`) callers compile, passing `SnapOptions::default()`. Their tests that expect curve snapping pass Lines on, or are adjusted.
- [ ] New core tests: each option alone, Markers and Lines together on an empty circle (centre), Lines only on an empty circle (no snap), connecting line with Lines only, Grid on Points (vertical, horizontal, crossing), the order (a symbol on a gridline goes to the symbol centre), Calibration with Grid off (no snap).

**Files to Touch:**
- `crates/digiplot-core/src/point_snap.rs`
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot-wasm/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
No formatting diff, no clippy warnings, all tests pass (including the new snap-option tests).

**Notes:**

Glossary terms: **Snap**, **Snap option** (in `.work/GLOSSARY.md`). Put `SnapOptions` where both `point_snap` and `editor` can use it, e.g. in `editor` or a small shared spot, re-exported from `lib.rs`. Keep `snap_to_line` unchanged. The wasm crate builds with `default-features = false`, so check that `cargo clippy --all-targets` covers it (it is a workspace member). Minimal caller change only: the settings and UI come in tickets 2 and 3.
