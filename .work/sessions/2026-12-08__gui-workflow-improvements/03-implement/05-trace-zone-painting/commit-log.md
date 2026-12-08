# Ticket 05: trace-zone-painting

**Status:** ✅ Done

## Local Test Result

Command: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (run as three steps, full output in `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/05-verification.txt`).

- `cargo fmt --check`: exit 0
- `cargo clippy --all-targets -- -D warnings`: exit 0
- `cargo test`: exit 0. digiplot 80 passed (new: `a_painted_stroke_becomes_one_undoable_stamp_that_trace_honours`, `painting_needs_an_active_dataset_and_a_point_on_the_image`, `the_zone_overlay_paints_include_green_and_exclude_red_over_the_crop_region`), core 220 passed, mcp 18 + 4 passed.
- The debug binary starts and stays up for 5 s with no panic (window not driven).

## Review Notes

Base commit: 857ac1db6591fc9ae60b0a8d19d39459b96e9541.

- Zone tool with Include, Exclude and Eraser brushes and an adjustable radius: new `Mode::Zone` (toolbar "Zone" button) and a panel section under the Trace controls with Include / Exclude / Eraser buttons (choosing one enters Zone mode), a Radius slider (1 to 100 image pixels) and a ring under the pointer showing the brush size in the brush colour. `state::Brush`, `brush_mode`, `slider_radius`.
- One stroke is one undoable step: `Drag::Paint` collects image points (a new point every 2 screen px, only on the shown region); release returns `Action::Paint`, applied through `state::add_zone_stamp`, which uses the core `Operation::AddZone` (Stroke shape), so the GUI, headless and Live mode share one path. A click paints a single-point disc. Esc cancels a stroke. No active Dataset gives "No active Dataset" at press. Space/right/middle drag still pan. Tested in `a_painted_stroke_becomes_one_undoable_stamp_that_trace_honours`: stroke becomes exactly one stamp, undo/redo, Trace restricted to the painted marker, exclude replaces include, include replaces exclude, eraser removes either.
- Overlay: `push_zones` (main.rs) rasterises the active Dataset's stamps (plus the stroke in progress, for live feedback) with core `rasterise_zones` over the Crop region, converts it with `view::zone_overlay` (green 0,190,60 / red 230,30,30, alpha 110) and sets one image layer in the canvas and the Loupe; rebuilt only when the stamps, Dataset or Crop change (`ZoneView` cache). Only the active Dataset's zones are shown (other Datasets' hidden). Shown in every mode.
- Trace uses the zones (ticket 04 path, unchanged); saved/restored through project.json by core (ticket 04 round-trip tests).
- Extra, as asked: "Clear zones" button (enabled with zones on the active Dataset) uses `Operation::ClearZones`, one undo step; a line shows the stamp count.
- `Drag` and `Action` lost `Copy` (they now hold a point list / stamp); `Drag` is `Default`, `drag_end` uses `mem::take`. Existing tests adjusted with `.clone()` only.

## Blockers / Challenges

None. Note for the parent: the Slint UI was compiled and the binary launched but the painting was not exercised by hand in a window; the overlay and ring placement follow the same mapping as the source image and markers.

## Commits

- 86239fa feat: paint Trace zones with include/exclude/eraser brush (ticket 05)

## Time Spent

8m (ticket-start.js to ticket-complete.js)
