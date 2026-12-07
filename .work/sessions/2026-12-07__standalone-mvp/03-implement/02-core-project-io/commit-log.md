# Ticket 02: core-project-io

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core`: fmt and clippy clean; 38 passed, 0 failed (8 new in `io::tests`: create/save/open equality, renamed folder + image load, JPEG kept as image.jpg, non-PNG/JPEG refused, existing folder refused, missing image, unknown/absent version, bad image name).

## Review Notes

All four criteria covered by tests. `Project` gained `image_file`, `image_width`, `image_height` (serde default). `Project::create(image, parent) -> (Project, folder)`, `save(folder)` (temp file + rename), `open(folder)`, `image_path(folder)`, `load_image(folder)` (image crate, png+jpeg features only). `project.json` has `format_version: 1` flattened beside the Project fields. `open` also rejects any `image_file` other than the two fixed names. Review rounds: 0.


**Parent (acceptance):** base 5c6e0d70db21132ade4b4e340bb5ab19b8cde964, no pre-existing changes. Parent re-ran fmt/clippy/test (38 passed) and read io.rs (format version check, atomic save, fixed image names, path-escape refusal, cleanup on failed create). Independent reviewer skipped: the project format is new (version 1, no existing data to migrate) and the change is local to one module the parent assessed directly. Accepted.

## Blockers / Challenges

None (first fmt/test run failed only on an unused import, fixed).

## Commits

- a39f333 feat(core): project folder create, save and open (ticket 02)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
