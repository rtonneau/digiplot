# Ticket 03: core-axis-detection

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot-core axes`: 17 axes tests plus one unrelated name match, 18 passed, 0 failed (output in `.scratch/tests/2026-12-07__add-mcp-capabilities-to-have-an-ai-assisted-digitization-work/evidence/03-axes-tests.txt`).
Also: `cargo fmt --check` clean, `cargo clippy --all-targets -- -D warnings` clean, full `cargo test` all green (152 core unit tests, 63 binary tests, 1 doc test; evidence/03-full-tests.txt).

## Review Notes

Base: 551d256af94ebe92dae999500e00891b0135d618. Pre-existing changes: none (clean tree). Mode: delegate (implementer opus, effort high).

- AC1 (frame lines): `detect_axes(image, region)` returns `x_axis` (longest band in the lower half, lowest on ties), `y_axis` (longest in the left half, leftmost), `top_frame` and `right_frame` when a similar band spans the same extent. Tests: box frame, no frame, Crop region at an offset (full-image coordinates, a longer decoy rule outside the crop is ignored), region clamped to the image.
- AC2 (ticks): `x_ticks` / `y_ticks`, ascending pixel positions. Tests: outward, inward and both-sided ticks; linear and log spacing (27 x ticks incl. 5 px minors; uneven log y ticks).
- AC3 (snap helper): `nearest_tick(ticks, at, radius)` plus `DetectedAxes::nearest_x_tick` / `nearest_y_tick`; tests for radius edge, ties, empty, NaN and negative radius.
- AC4 (synthetic tests): blur (sigma 0.7), half-pixel antialiasing, curve crossing both axes (including a slanted stroke that looks like a tick on both sides, and a short overshoot), light grey gridlines, blank white / transparent / 0x0 / 1x1 / solid dark images, region outside the image: none panic, no axes.
- Extra for the consumers: `DetectedAxes` and `AxisLine` are serde structs (round-trip test); `plot_area()` gives the rectangle between the axis line centres (ticket 04); the searched `region` is returned.
- Changed after a first test run: a slanted crossing stroke was reported as a tick (it has dark runs on both sides). The "drop the minority side" rule became "drop the minority kind (below-only, above-only, both)", since a real plot's ticks all point the same way.
- Known limits (documented in the module): a tick that coincides with the other axis (the origin) is a long stroke and is not reported; the axis is looked for in the lower / left half of the searched region, so an uncropped page with the plot in its upper half should be cropped first; only real PDF renders were not available, so thresholds (luminance 160, tick 4-40 px, 8 px wide) are tuned on synthetic images only. `clamp_region` is a local copy of the one in `agent_view.rs`, to stay within the ticket's files.

Parent acceptance (no independent reviewer: new self-contained core module with no persisted state or public-format change; its consumers in tickets 04, 05 and 07 exercise it again): parent re-ran fmt --check, clippy -D warnings, cargo test (63 + 152 + 1, 0 failed) and checked the API (DetectedAxes serde, plot_area, nearest_x/y_tick, nearest_tick). Noted, not actionable now: `clamp_region` duplicates the one in agent_view.rs; thresholds tuned on synthetic images only.

## Blockers / Challenges

None beyond the first-run failure noted in Review Notes (fixed).

## Commits

- 721088a feat(core): Axis detection of frame lines and ticks (ticket 03)

## Time Spent

6m (ticket-start.js to ticket-complete.js)
