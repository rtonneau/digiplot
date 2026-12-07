# Ticket 03: image-colours

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: all green. digiplot-core lib 82 passed (incl. 7 new `colours::tests`), digiplot 36 passed, integration 1 passed (1 ignored, pre-existing).

## Review Notes

Parent: base be5631443b07e6c27de34f1d5c2e84dc092c8232; pre-existing changes: only gps session state under .work/ (parent-owned).

- AC1: `colours::image_colours(&RgbaImage, Option<CropRegion>)` skips low saturation (<0.5), near-black, near-white and transparent pixels, bins RGB at 16 levels, ranks by count (BTreeMap, ties by bin key: deterministic), merges near-duplicates (RGB distance <70, or a paler tint within 15 degrees of hue), drops edge noise (<5% of the top count), max 8.
- AC2: grid stride so about 250k pixels are read (test: 4000x4000 image).
- AC3: synthetic test (white, black axes, anti-aliased red long curve and blue short curve) returns [red, blue]; crop on blue only returns [blue]; no near-duplicates.
- AC4: `colours::starting_colour(project, image_colours)` (first unused Image colour within distance 40, else `Project::next_colour`); `Project::add_dataset_with_image_colours`; `add_dataset` delegates with no Image colours (behaviour unchanged). UI add-Dataset and the auto-created first Dataset in Pick mode use it.
- UI: Session keeps the decoded image, the cached colours and the Crop they were computed for; `App::refresh_colours` runs from `frame()` (called on load, crop set/clear, undo/redo of a crop), recomputing only when the Crop differs.
- Changed after first run: the crop test failed because pale anti-aliasing blends formed their own bin; added the same-hue tint merge. Core re-exports `image::RgbaImage` so the app needs no new dependency.

Parent: no independent reviewer. The change is localized and low-risk: a new pure core module with 7 tests, plus a small app wiring. It touches no persisted state, Export or public delivery. The parent read the app and project diff: the colours are cached and recomputed in frame(); undo/redo of a crop goes through frame() (history_step, crop_changed); add_dataset is unchanged for callers that pass no image colours. The parent re-ran fmt && clippy && test: exit 0 (evidence/ticket03-verify-parent.txt). Accepted. The thresholds are tuned on synthetic images only.

## Blockers / Challenges

None beyond the tint-merge fix above. Not exercised in the running UI (no GUI run); the app wiring is covered by compile and clippy only. Colour thresholds are tuned on the synthetic image.

## Commits

- 26a9950 feat(core): image colour suggestions and image-based starting colour (ticket 03)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
