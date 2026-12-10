# Ticket 01: shared-marker-detector

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] One marker detector in `digiplot-core` (in `point_snap.rs` or a new `markers.rs`) finds Marker symbols in a region, given a colour, a metric and a tolerance. It closes outline gaps of up to 2 px (a closing with radius 1) before the hole fill.
- [ ] `point_snap::snap_point` uses it. All existing point_snap tests pass.
- [ ] A new test draws a 2 px anti-aliased open ring of about 9 px diameter, with a profile like the user's (see Notes). It asserts that a click inside or on the ring snaps to the ring's centre at ΔE 15 with Markers on (`PointSnapKind::MarkerSymbol`, centre within 0.5 px).
- [ ] A test with two such rings whose outlines are 3 px apart finds two symbols, each snapping to its own centre.
- [ ] Auto-trace `TraceKind::Markers` uses the shared detector. Trace tests pass, and any assertion changed is explained in the commit message.
- [ ] Module docs (point_snap, trace) describe the gap-closing step and the shared detector.

**Files to Touch:**
- `crates/digiplot-core/src/point_snap.rs`
- `crates/digiplot-core/src/trace.rs`
- `crates/digiplot-core/src/lib.rs` (only if a new `markers` module is added)

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass, including the new thin-ring tests. Clippy and fmt report nothing.

**Notes:**

Root cause, reproduced on the user's image: at ΔE 15 the anti-aliased ring has gaps, `fill_holes` only fills fully enclosed background, and the 5 px opening then removes the 2 px outline. At ΔE 30 the same ring snaps. The user's ring (image around x 480..490, y 295..305) is about 9 px across with a 2 px outline. Its core pixels are about (14..60, 19..60, 247..254), and its outline has stretches of lighter pixels about (90..130, 90..135, 250..255) that drop out at ΔE 15. Its inside is about (205..254, 205..254, 248..254). Build the synthetic ring to match that profile, with colour (24, 23, 252). Keep `snap_point` cheap (window-only); the shared detector must work both on a window (snap) and on the Auto-trace search grid.
