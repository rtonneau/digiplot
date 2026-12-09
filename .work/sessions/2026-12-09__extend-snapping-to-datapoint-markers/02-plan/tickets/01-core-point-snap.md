# Ticket 01: core-point-snap

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] A public core function (e.g. `snap_point(image, x, y, radius, colour, metric, tolerance) -> PointSnap { x, y, kind }`, kind `MarkerSymbol | Curve | None`) in a new module next to `snap.rs`, exported from `lib.rs`, reading only a bounded window around the position.
- [ ] Pixels match the colour with the same test as Auto-trace (`ColourMetric`, tolerance); other colours are ignored.
- [ ] Marker symbols: thin strokes (connecting line, error bars) are removed before blobs are formed, so a symbol on a line or with error bars snaps to the symbol body's centre; filled and open symbols (dot, circle, square, triangle) snap to their centre, defined as the centroid of the symbol body with its holes filled (an open symbol's ring filled in); the position inside a symbol or within the radius of its edge snaps.
- [ ] The window reaches the radius plus the largest Marker symbol size (a named constant, e.g. 40 px), capped, so a click on the edge of a large symbol still finds its centre.
- [ ] With no symbol near: the nearest matching stroke pixel within the radius gives a snap to the stroke's centre across its thickness (nearest point on the centre line), on flat and steep stretches.
- [ ] A symbol wins over a curve when both are within the radius; nothing within the radius → `None`, position unchanged.
- [ ] Unit tests on synthetic images cover: filled dot, open circle, square, symbol on a connecting line, symbol with symmetric error bars, filled and open triangle (centroid, within 0.5 px), symbol of another colour (ignored), plain horizontal and steep curve (stroke centre), empty area (no snap), symbol beside a curve (symbol wins), click on the edge of a large (~30 px) symbol, tolerance 0 and an out-of-range tolerance (no panic), and a large image where adding ink far outside the window does not change the result.
- [ ] Module doc comment describes the method and its known limits, in the style of `snap.rs`.

**Files to Touch:**
- `crates/digiplot-core/src/point_snap.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot-core/src/trace.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core point_snap && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All point_snap tests pass; clippy and fmt report nothing.

**Notes:**

Reuse `trace::{ColourMetric, delta_e, srgb_to_lab}` and the colour-match helper Auto-trace uses (make it `pub(crate)` if needed, don't duplicate). Window/reach constants can mirror `snap.rs` (`MAX_RADIUS`, `MIN_REACH`, `MAX_REACH`). Stroke removal: e.g. a morphological opening whose size comes from the local stroke thickness, or a per-pixel local thickness test; open symbols' centre = centre of the ring (fill holes or use the blob's bounding/hull centre). Positions are f64 image pixels, pixel centre at +0.5, y down.
