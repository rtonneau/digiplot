# Ticket 03: marker-list-model-ops

**Status:** ✅ Done

## Local Test Result

Verification Step, run from C:DEVRUSTdigiplot:

```
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Result: every test binary passes (digiplot-core lib 586 passed, 1 ignored = the release timing test; project_zip 10; literarthur_import 1 passed, 1 ignored as before because it needs the literarthur binary; digiplot-mcp 28 + 6; digiplot 110). Clippy with `-D warnings` and `cargo fmt --check` print nothing. Summary kept in `.scratch/tests/2026-12-10__marker-list-clear-dataset/evidence/cargo-test-summary.txt`.

Detect timing, release mode (AC 8): `cargo test --release -p digiplot-core detect_markers_timing -- --ignored --nocapture`, a 900x700 image with 20 thin anti-aliased rings joined by a same-colour connecting line, ΔE 15, whole image searched, through `apply_with_image` (so it includes the project clone and the colour test over every pixel). Four runs: **113 ms, 141 ms, 133 ms, 123 ms** (about 125 ms; the evidence file preserves the last three), 20 markers found each time. Under the 300 ms limit, so nothing to stop for before ticket 4. Output in `evidence/detect-timing-release.txt`.

## Review Notes

Parent: base d0f7a5d40a20d283f64c6e45172e09fd0f10dd2d; working tree clean before the ticket; recovery passes used: 0.

Checked against the Acceptance Criteria:

1. Model: `Dataset.markers: Option<MarkerList>` (`detected`, `boxed`, `removed`, each a `Vec<Point>`), `#[serde(default, skip_serializing_if = "Option::is_none")]`, documented on the structs. Tests: an old Dataset/Figure loads with `None` and writes no `markers` key; the documented JSON round-trips; a list round-trips through `project.json`/`figure.json` and the Project file zip (`project_file.rs`).
2. `detect_markers`: new `trace::detect_markers_in_area` builds Auto-trace's own Grid (Crop region, plot frame, Trace zones) and runs the shared `find_symbols`; the op rebuilds `detected`, keeps `boxed`, skips a detection within a symbol size (diameter of a circle of the symbol's area) of a removed position. Tests: one undo step, thin ring at ΔE 15, crop/exclude/include zones, re-Detect keeps a boxed marker and a removal, same-image re-Detect is no change, refusals (no image, no dataset, bad tolerance).
3. `add_marker`: new `markers::boxed_centroid` (colour mask of the box, gaps closed and holes filled with the detector's own closing, centroid; else the box centre). A listed marker inside the box is selected (nearest to the box centre), nothing added, no undo step; the outcome has `selected_marker` (and `new_marker` for an added one). Tests cover each case and the refusals (no image, non-finite or non-positive box).
4. `remove_marker`: detected index goes into `removed`, boxed index just goes; refused with no list or an out-of-range index.
5. `markers_to_points`: all or `indices` in the order given, skipping a marker with a Point within 2 px (<= 2.0), also against Points added in the same op; nothing to add is "no change", no undo step; refused with no list or a bad index.
6. `DatasetState.markers` (absent when no list) exposes the list in `ProjectState`; indices count detected then boxed (`MarkerList::listed`).
7. JSON shapes added to the ops.rs module doc; `OpError::NoImage` text now names the three ops that need the image.

Choices to review: (a) beyond the ticket text, Detect also leaves out a detection within a symbol size of a boxed marker, so a boxed symbol that the detector later finds is not listed twice (test `a_detection_on_a_boxed_marker_is_not_listed_twice`); (b) Detect keeps every symbol, without Auto-trace Markers' median size filter, since the user reviews the list; (c) `add_marker` also needs the image (the ticket only says so for Detect, but the centroid reads pixels); (d) `x`, `y` of `add_marker` is the box's top-left corner, as for a rect zone. Review rounds so far: 0 (nothing changed after review). Not done here, by scope: MCP tool wrappers and docs/mcp.md (ticket 5), the editor and web wrappers (tickets 6, 7).

Independent review (persisted state + public Operations), base d0f7a5d: no defects, three P3 notes. Dispositions: (1) Detect also skips detections within a symbol size of a boxed marker: intended dedupe, kept (a boxed marker must not be listed twice). (2) `add_marker` needs the image even when it only selects: accepted, every caller (UIs, MCP headless and live) has the image. (3) the 113 ms timing run is not in the evidence file: log now says the file keeps the last three runs. Parent re-ran full `cargo test` (all ok), clippy and fmt --check: clean. Accepted.

## Blockers / Challenges

None blocking. Small ones: the new round-trip test had to merge `figure.json` into the zip's files (the older in-memory zip test only swaps `project_json`, so it does not exercise Dataset content); a NaN tolerance cannot be used in a History-equality refusal test (NaN != NaN), so a negative tolerance is used.

## Commits

- 5745ec3 feat: Marker list per Dataset with detect, box, remove and to-Points Operations (ticket 03)

## Time Spent

15m (ticket-start.js to ticket-complete.js)
