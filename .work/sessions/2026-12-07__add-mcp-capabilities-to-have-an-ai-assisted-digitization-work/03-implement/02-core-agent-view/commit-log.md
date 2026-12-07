# Ticket 02: core-agent-view

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot-core agent_view`: 9 passed, 0 failed. Also `cargo fmt --check` (clean), `cargo clippy --all-targets -- -D warnings` (clean), full `cargo test`: 63 + 135 + 1 passed, 0 failed. Output in `.scratch/tests/.../evidence/02-cargo-test.txt` and `02-agent-view-tests.txt`.

## Review Notes

Base: 18ce453d39f0d89fe0ce7ab84da8adfbd90674c0. Pre-existing changes: none (clean tree). Mode: delegate (implementer sonnet, effort medium).

- AC1: `render_agent_view(project, image, region, zoom, max_size)` in `agent_view.rs` returns `(RgbaImage, AgentViewInfo)`. Region defaults to the Crop region, else the whole image; nearest-neighbour scaling; grid at 1/2/5 x 10^k steps (lines at least 90 output px apart), labelled with full-image coordinates (x along the top, y along the left); marks drawn by `overlay::draw_marks`, factored out of `render_overlay` (the text, rect and marker helpers are now `pub(crate)`).
- AC2: long side capped at `max_size` (default 1568, `DEFAULT_MAX_SIZE`); an explicit zoom over the cap is reduced; `AgentViewInfo` has region x/y/width/height, scale, grid_step and output size (serde). Automatic scale is at most 8x.
- AC3: tests cover tick positions and label/line pixels, clamped region and refusal (`OutsideImage`, `BadScale`), cap, nearest-neighbour blocks, and mark positions at the scaled coordinates. Overlay tests still pass unchanged.
- Legibility: sample rendered (`DIGIPLOT_SAMPLE_AGENT_VIEW=<path> cargo test -p digiplot-core agent_view`) to `.scratch/tests/.../02-agent-view.png` (whole image) and `02-agent-view.png.zoom.png` (region at ~8x); viewed both: labels and marks are legible. Marks are small (marker radius 3 px) at low zoom but visible.
- Region is rounded outwards to whole pixels and clamped; a region missing the image is refused. Labels are drawn last, so they can cover a mark at the top or left edge.

Parent acceptance (no independent reviewer: localized, low-risk core addition; the overlay.rs change is a pure extraction of `draw_marks` with identical drawing calls, existing overlay tests pass): parent re-ran fmt --check, clippy -D warnings, cargo test (63 + 135 + 1, 0 failed) and inspected the zoomed sample render (grid labels in full-image pixels, Calibration crosses and a Point legible). Criteria met.

## Blockers / Challenges

None. (A clippy needless_range_loop in the grid blend and two test mistakes of mine were fixed along the way.)

## Commits

- 1e683e5 feat(core): Agent view with a labelled pixel grid (ticket 02)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
