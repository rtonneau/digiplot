# Ticket 01: core-model

**Status:** ✅ Done

## Local Test Result

Ran `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core`: fmt and clippy clean; 30 unit tests passed, 0 failed (calibration round trips for lin/lin, log/lin, lin/log, log/log included).

## Review Notes

Checked each criterion against a test: Calibration both directions and 1e-9 round trips for the four scale combinations; log refuses values <= 0 (on set_point, on switching scale to log, and in to_pixel); same pixel or same value on one axis refused (`CalibrationError`, with messages); Dataset names trimmed, non-blank, unique (also on rename); Points are pixels, `point_value` returns `Calibration(Incomplete)` until the Calibration is complete; Metadata all optional with `Source`/`RecordType`/`XCondition` enums (2/4/9 values, serde and FromStr reject others); `CropRegion` rectangle in full-image pixels; `History::edit` snapshots, clears redo on a changed edit, restores on error, ignores no-op edits; all types derive Serialize/Deserialize, round trips tested. Review rounds: 0 (self-check only). API notes for later tickets: datasets addressed by index; `Project` has no image fields yet (ticket 2 adds them); serde_json is a dev-dependency only.


**Parent (acceptance):** base baa715b (full: see `git rev-parse baa715b`), no pre-existing changes besides session state. Delegated to a Sonnet implementer; parent re-ran fmt/clippy/test (30 passed) and inspected the public API against the Acceptance Criteria. Independent reviewer skipped: a new, localized, in-memory model with no I/O, persisted state or public interface consumed yet; covered by unit tests. Accepted.

## Blockers / Challenges

None

## Commits

- b6fd773 feat(core): calibration, datasets, metadata, crop region and undo history (ticket 01)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
