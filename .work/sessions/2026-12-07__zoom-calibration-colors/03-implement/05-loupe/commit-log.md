# Ticket 05: loupe

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`, run as three steps (output in `.scratch/tests/2026-12-07__zoom-calibration-colors/evidence/05-verify.txt`):

- `cargo fmt --check`: clean.
- `cargo clippy --all-targets -- -D warnings`: no warnings.
- `cargo test`: digiplot 48 passed (7 new Loupe tests in `view.rs`: `loupe_sits_below_right_of_the_pointer`, `loupe_flips_at_the_right_and_bottom_edges`, `loupe_stays_inside_the_canvas`, `loupe_does_not_cover_the_pointer_when_there_is_room`, `loupe_visibility_rules`, `loupe_factors`, `loupe_magnifies_the_view_around_the_pointer`), digiplot-core 82 passed, doc-tests ok.
- Smoke run: `./target/debug/digiplot.exe` starts and stays up for 6 s (stopped by `timeout`, exit 124), no panic.

## Review Notes

Parent: base 151b3e4883a5fb2a87391f9a928815eedffa2925; pre-existing changes: only gps session state under .work/ (parent-owned).

Checked against the Acceptance Criteria (the GUI could not be seen, so the visual ones rest on the code and the compiled Slint, not on a screenshot):

- Loupe geometry: `view::loupe_origin` puts the 160 px square 20 px below and right of the pointer, flips to the left/above near the right/bottom edges, and clamps inside the canvas (pinned at 0 if the canvas is smaller). `View::loupe` gives its zoom (view zoom × factor) and the image pixel under the pointer, which `app.slint` puts at the Loupe's centre (`lx`/`ly`/`llen`). It shows the image (clipped to the Crop region like the canvas, pixelated from zoom 3), the Points, the Calibration crosses and a centre crosshair.
- Visibility: `view::loupe_visible(factor, always, aiming, over_canvas)`; `aiming` is Calibrate or Pick. `App.pointer` is set by `moved` and cleared by `left` and on loading a Project, so the Loupe hides when the cursor leaves the canvas or the row is off. The visibility is recomputed in `push`, so wheel zoom and mode changes update it.
- Side panel: a "Loupe" group in the right panel with off / 2× / 4× / 8× buttons and an "Always show" checkbox, 4× by default (`DEFAULT_LOUPE_FACTOR`). The state lives in `App` only (`loupe_factor`, `loupe_always`); nothing touches the Project or `project.json`.
- No pointer interception: the Loupe is a `Rectangle` with `clip` and non-input children. In Slint 1.19.1 `Rectangle` and the `Clip` item return `ForwardAndIgnore` / `EventIgnored` for mouse events (`i-slint-core/items.rs`), so clicks, drags, hover and wheel reach the canvas's `TouchArea` below.
- Pure helpers with unit tests: placement, flip, visibility, factors and the magnification mapping are in `view.rs`.
- Reuse: the Point marker and Calibration cross drawing was moved unchanged into `PointMark` and `CrossMark` components so the canvas and the Loupe draw the same thing from the same `markers` and `crosses` models.
- Not verified without seeing the window: the exact look (crosshair contrast, tag placement in the Loupe) and `cargo run` following the cursor in Pick mode.

Parent: no independent reviewer, because the change is UI-only in the app crate and core is untouched. The parent read the Slint diff. The PointMark/CrossMark extraction keeps the canvas drawing as it was, with the same sizes, colours and offsets. The Loupe is a clipped Rectangle placed after the TouchArea, and Rectangles take no pointer events. The parent re-ran fmt && clippy && test: exit 0 (evidence/ticket05-verify-parent.txt). Accepted. The Loupe's look was not seen by hand.

## Blockers / Challenges

None

## Commits

- 0c67d10 feat(ui): floating loupe with 2x/4x/8x and always-show option (ticket 05)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
