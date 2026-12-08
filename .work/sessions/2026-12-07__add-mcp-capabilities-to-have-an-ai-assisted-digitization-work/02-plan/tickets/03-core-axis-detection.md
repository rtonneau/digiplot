# Ticket 03: core-axis-detection

**Model:** heavy
**Model (Jev):** opus-5 (confidence 0.22)
**Effort:** high

**Acceptance Criteria:**
- [ ] `digiplot-core` detects the plot frame within the Crop region (or whole image): the x axis line (long dark horizontal run near the bottom) and the y axis line (long dark vertical run near the left), plus top/right frame lines when present, as pixel positions.
- [ ] It detects tick marks on the x and y axis lines (short perpendicular runs, inside or outside) and returns their pixel positions sorted along the axis.
- [ ] A helper returns the nearest detected tick to a pixel within a given radius (used later by the GUI snap).
- [ ] Unit tests on synthetic plots (drawn with `image`): linear and log tick spacing, inward and outward ticks, a slight antialiasing blur, a plot with a curve crossing the axis; a blank image returns no axes without panicking.

**Files to Touch:**
- `crates/digiplot-core/src/axes.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core axes
```

Expected:
The new axes tests pass.

**Notes:**

Darkness threshold on luminance; axis = longest qualifying run in the lower/left part of the region. Detection returns candidates; it never sets the Calibration (values come from the labels the model reads).
