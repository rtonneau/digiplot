# Ticket 04: csv-and-export-all

**Status:** ✅ Done

## Local Test Result

Ran `cargo test -p digiplot-core csv` (5 passed), `cargo test -p digiplot-core export_all` (2 passed), `cargo clippy --all-targets -- -D warnings` (silent), `cargo fmt --check` (ok) and the full `cargo test` (111 + 304 + 1 + 22 + 5 passed, 0 failed).

## Review Notes

`export_csv(figure, CsvLayout)` shares `dataset_rows` with `export_wpd` (same validation, order, rounding, refusal). Long: `dataset,x,y`. Wpd: names row (name plus empty cell), `X,Y` row, side by side, short Datasets padded with empty cells. Fields RFC 4180 quoted; `
` line ends like the JSON. Datasets without Points are left out. `export_all` writes `<name>.json/.csv/.overlay.png` with `-2`, `-3` clash suffixes; skips uncalibrated, no Points, image missing (and reports a failed export as `SkipReason::Failed`). It falls back to the project folder for the image when `figures/<slug>/` does not exist (format 1), since it takes no ProjectFile. Overlay PNG writing factored into `overlay::write_overlay_png`.


**Parent review (base 8eed04ef6ecce77ccb481b92a3977dc42ee5105f):** no independent reviewer: a localized, additive core change (new export_csv/export_all, export_wpd's loop moved unchanged into dataset_rows); the parent inspected the diff directly. The JSON bytes are guarded by the unchanged literarthur_import fixture test and the existing export tests. The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted: criteria met. The extra Failed skip reason and the format-1 image fallback are reasonable additions.

## Blockers / Challenges

None

## Commits

- 95b5805 feat: CSV export (long and WPD layouts) and Export all (ticket 04)

## Time Spent

4m (ticket-start.js to ticket-complete.js)
