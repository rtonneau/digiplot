# Ticket 04: core-auto-trace

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.41)
**Effort:** high

**Acceptance Criteria:**
- [ ] Auto-trace line: for a target colour and tolerance, inside the Crop region and the detected frame and excluding the axis lines, it finds per pixel column the matching pixel runs, follows the curve through gaps, and samples it at the Project's snap-x values when set, else at N points even in data x (log-even on a log x axis); it needs a complete Calibration.
- [ ] Auto-trace markers: centroids of connected blobs of the target colour (size filtered), one Point each, ordered by x.
- [ ] An `Operation::AutoTrace { dataset, kind, n, tolerance, replace }` replaces the Dataset's Points in one undo step; it refuses a non-empty Dataset unless `replace` is true, and refuses when nothing matched.
- [ ] Unit tests on synthetic plots: a coloured line (linear and log x) sampled at snap-x and at N; dashed line with gaps; two curves of different colours; scatter markers; black axes not traced.

**Files to Touch:**
- `crates/digiplot-core/src/trace.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core trace
```

Expected:
The new trace tests pass.

**Notes:**

Colour distance in RGB (Euclidean) with a default tolerance tuned on the tests; the Dataset colour is the default target. Snap-x values are data x; convert with `Calibration::to_pixel`.
