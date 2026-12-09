# Ticket 05: core-line-snap

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] New core module `digiplot-core/src/snap.rs` (exported from lib.rs) with a function taking an `RgbaImage`, an image-pixel position and a radius in image pixels, returning the snapped position and what it snapped to: nothing, a vertical line, a horizontal line, or a crossing.
- [ ] A straight horizontal or vertical line whose colour differs from the local background by more than a documented threshold is found: black axis, dark tick, light-grey gridline (e.g. RGB 200,200,200 on white), coloured frame; the returned coordinate is the line's centre across its thickness (a 1-px line on row 100 gives 100.5, as in axes.rs).
- [ ] Near a crossing of a vertical and a horizontal line (both within the radius), the result is the crossing, both coordinates snapped.
- [ ] Dashed/dotted gridlines (gaps up to a documented length) are still found; a short isolated blob or a text glyph is not a line; a sloped stroke drifting at least 1 px per 4 px is not a line (a locally flat curve stretch may count, as the resume accepts).
- [ ] Nothing within the radius gives no snap (position unchanged); positions outside the image, NaN, or a non-positive radius are handled without panic.
- [ ] Only a window around the position is scanned: a test shows a line outside that window (e.g. far away in a large synthetic image) is ignored.
- [ ] Unit tests on synthetic images cover each case above; the chosen thresholds (difference, minimum run length, gap bridging, window size) are documented in the module doc and the ticket report.

**Files to Touch:**
- `crates/digiplot-core/src/snap.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core snap
```

Expected:
fmt and clippy clean; the new snap tests pass.

**Notes:**

See axes.rs for the conventions (pixel centres, luminance, gap bridging) and keep the method plain and documented at module level like axes.rs. The scan window must extend beyond the radius along each line so straightness/length can be judged (e.g. a few times the radius). Glossary: **Snap**. `detect_axes` stays as is (MCP, Auto-trace use it).
