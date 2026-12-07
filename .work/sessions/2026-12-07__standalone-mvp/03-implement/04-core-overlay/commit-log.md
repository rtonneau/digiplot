# Ticket 04: core-overlay

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core` exit 0: 56 lib tests passed (6 new in `overlay`), 1 integration test passed, 1 ignored (doctest/other, pre-existing). Output in `.scratch/tests/2026-12-07__standalone-mvp/evidence/04-verification.txt`. Sample overlay (synthetic 300x220 image, 2 Datasets plus an empty third in the legend): `.scratch/tests/2026-12-07__standalone-mvp/04-sample.overlay.png`; opened and checked by eye (legend, markers, polyline, X1/Y1 labels visible; X2 label sits next to X1 on this small image, Y2 and the beta Point are hidden under the legend box, which is drawn last).

## Review Notes

AC1: `render_overlay` draws the Crop region (else the whole image; a Crop region missing the image falls back to the whole image), Calibration crosses with `X1/X2/Y1/Y2 <value>` labels (value via the export's `format_value`), per-Dataset polylines (sorted by pixel x, same order as the Export's x order on a monotonic axis) with markers on top, and a legend. Works with an incomplete Calibration; far or non-finite Points are clipped or skipped (segments clipped Liang-Barsky before Bresenham). AC2: `save_overlay` writes `<export_name>.overlay.png`; test checks identical bytes across two saves. AC3: tests check output size equals the crop and marker centre pixels equal the Dataset colour. No review rounds yet. Deviation: signature is `render_overlay(&Project, &RgbaImage)` because a Project holds no pixels; `save_overlay(&Project, &Path)` loads the image from the folder. Dependency added: `font8x8` 0.3.1 only (lines, crosses, discs drawn by hand, no imageproc). Fixed during work: cross halo overwrote the other arm; label clamping covered the cross.

### Correction pass 1

Parent found the legend covering the figure and X1/X2 labels overprinting. Reworked `overlay.rs`: the image area (Crop region) stays pixel-for-pixel at the top-left; only crosses, markers, polylines and short tags (X tags below the cross, Y tags to its left, white 1px outline, clipped to the area) are drawn on it. Calibration values (`X1 = 0.0  (px 100.0, py 420.0)`, "not set" when absent), axis scales and the legend (swatch, name, point count) moved to a white band below the area; the output is as wide as the area or wider when the band text needs it. Tests updated: output is crop-sized plus band (band white under the area), source pixels kept outside marks, close X1/X2 tags both present under their crosses, marker colour, determinism and the uncalibrated case still hold. Re-ran fmt/clippy/test: exit 0, 58 lib tests. Sample regenerated at 600x450 with X1/X2 40 px apart (`.scratch/tests/2026-12-07__standalone-mvp/04-sample.overlay.png`) and inspected: nothing covers the figure, tags are separate.


**Parent (acceptance):** base 10f8d52f5ac3b06f41735d8ba6428751aa4ff838, no pre-existing changes. The parent inspected the first sample: the legend covered data and the X1/X2 labels overprinted. One correction pass, done by the same implementer (band below the image, tags only on the image). The parent viewed the regenerated 600x450 sample (clean) and re-ran fmt/clippy/test (58 + 1 passed). Accepted deviation: `render_overlay(&Project, &RgbaImage)` takes the image, because a Project holds no pixels. The output is the Crop region plus a band below it. Independent reviewer skipped: a deterministic output-only renderer with no persisted state, assessed directly from its output and tests.

## Blockers / Challenges

None beyond the two drawing bugs above, both found by the unit tests. The earlier legend/label overlap was fixed in Correction pass 1.

## Commits

- 18a4034 feat(core): overlay PNG with calibration band and legend (ticket 04)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
