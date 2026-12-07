# Ticket 03: core-export-wpd

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step from the repository root (Windows 11, `literarthur 0.1.0 (build 907cd3c8d1875d5d)` from PATH, `$LITERARTHUR_BIN` unset):

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test -p digiplot-core --test literarthur_import -- --ignored --nocapture
```

Exit 0. Full output: `.scratch/tests/2026-12-07__standalone-mvp/evidence/03-verification.txt`. Summary:

- `cargo fmt --check`: clean. `cargo clippy --all-targets -- -D warnings`: no warnings.
- `cargo test`: digiplot-core unit tests 50 passed (12 new in `export`); `literarthur_import`: `fixture_is_current` passed, the import test ignored.
- `cargo test ... -- --ignored`: `literarthur_imports_the_fixture` passed:
  - `literarthur --root <tmp> digitise Doe_2020 <fixture> --page 3 --type gvalue --x dose --x-unit Gy --y-unit "molecules/100 eV" --figure "Fig. 1" --source main` (arguments built by `digitise_args`) printed `added 8 record(s), skipped 0 already present` (8 = the fixture's points; the empty Dataset `e-aq` is left out).
  - `records.yaml` has `Doe_2020#gvalue-1` to `-8`, all with `figure: {name: "Fig. 1", file: "fig-1.json"}`, values copied as floats (`g: {value: 1.0, ...}`, `dose: {value: 50.0, ...}`). The copied `digitised/fig-1.json` is byte-identical to the fixture.
  - A second import printed `added 0 record(s), skipped 8 already present`.
  - `literarthur --root <tmp> check --paper 2020_Doe_fixture --json` printed `{"errors":[],"papers":1,"warnings":[]}` (exit 0).

## Review Notes

Checked against the Acceptance Criteria:

- **WPD 4.x shape**: `export_wpd(&Project) -> Result<String, ExportError>` writes `version: [4, 2]`, one `axesColl` entry (`name: "XY"`, `type: "XYAxes"`, `isLogX`, `isLogY`, `noRotation: true`, 4 `calibrationPoints` X1, X2, Y1, Y2 with px/py/dx/dy), and `datasetColl` entries with `name`, `axesName: "XY"`, `data[{x, y, value: [x, y]}]`. The calibrationPoints' dx/dy follow WPD's convention as I remember it (X points: own x and Y1's y; Y points: X1's x and own y). I did not check this against WPD's source, and LiterArthur does not read these fields. Test `export_has_the_wpd_shape`.
- **6 significant digits, always floats, byte-identical**: one formatting function (`format_value`): round with `{:.5e}` (correct rounding of the exact binary value, like Python's `%.6g`), then write the result as Python's `repr` would (`10.0`, `0.123457`, `1.5e-07`, `1e+16`; plain decimals for exponents -4..15). The JSON is written by hand (strings escaped through serde_json), not by serde_json's float writer. The same format covers values, pixel x/y and px/py/dx/dy. Tests: `rounds_to_six_significant_digits_as_floats` (each case re-parses as a JSON float and re-formats to the same text), `rounding_is_idempotent`, and `export_is_byte_identical_and_survives_save_and_open` (export twice, then save, open, export, plus `save_export`, using awkward pixels such as `0.1 + 0.2`). To make save and reopen bit-exact, `Cargo.toml` now enables serde_json's `float_roundtrip` feature; without it serde_json's parser can be one ULP off.
- **Sort, empty Datasets, Calibration**: Points are sorted with a stable sort on the rounded x, so equal x stay in pick order. Datasets without Points are left out. Without a complete and valid Calibration the export returns `ExportError::Calibration` with the reason (incomplete, same pixel, ...). Two refusals were added to protect LiterArthur's contract: a value that is not finite (a log axis overflow, `NotFinite`), and a blank or duplicate Dataset name among the exported Datasets (`DatasetName`), which can only come from a hand-edited project file.
- **`export_name`**: slug of the figure name (ASCII letters and digits lowercased; any other run of characters becomes one `-`; no `-` at either end: `Fig. 35` -> `fig-35`), else the slug of the Project name, else `export`. The result is always a plain file name, as `literarthur digitise` requires. Added `export_file_name` (`<name>.json`) and `save_export(&Project, folder)`; ticket 06 needs both.
- **`digitise_command(&Project, export_path)`**: built from `digitise_args`, the argument list, which the integration test runs against the real binary. Each metadata field that is set adds its option (`--page --type --x --x-unit --y-unit --figure --source --note --snap-x...`). A blank text field counts as unset. An unset paper becomes the placeholder `'<paper>'`. Quoting (`shell_quote`) works in both POSIX shells and PowerShell: an argument with only safe characters stays bare; otherwise it goes in single quotes; if it contains a `'`, double quotes; only an argument holding both `'` and one of `` " $ \ ` ! `` falls back to POSIX-only `'\''` quoting.
- **Fixture and integration test**: `tests/fixtures/fig-1.json` is written by the exporter (`DIGIPLOT_BLESS=1 cargo test -p digiplot-core --test literarthur_import` rewrites it). `fixture_is_current` compares it byte for byte, after turning CRLF into LF: `core.autocrlf` is on here, so a fresh Windows checkout gives the fixture CRLF line ends. A `.gitattributes` entry (`crates/digiplot-core/tests/fixtures/*.json -text`) would keep the checkout LF; it is outside this ticket's files, so the parent decides. The ignored test builds the scratch base in a `tempfile` temp dir (never inside LiterArthur) and finds the binary through `$LITERARTHUR_BIN`, else PATH; it panics with a clear message if the binary is missing. It checks the record count, that a repeat import adds nothing, and that `check --paper` reports no error.
- Scope: changed `crates/digiplot-core/{Cargo.toml, src/lib.rs}`; added `src/export.rs`, `tests/literarthur_import.rs`, `tests/fixtures/fig-1.json`. No LiterArthur file was written; its sources were only read.


**Parent (review and acceptance):** base 53c1b9937eb023632cdb5564999a5ab05d9acd03, no pre-existing changes. The parent added `.gitattributes` (`crates/digiplot-core/tests/fixtures/*.json -text`) so the fixture stays byte-exact on Windows checkouts.
Independent review (Opus, fresh context, base 53c1b99): all Acceptance Criteria met, 2 findings, both P3:
- export.rs digitise_args: a value starting with `-` was read as an option by clap → fixed by the parent: such values are emitted as `--name=value`.
- export.rs shell_quote: curly single quotes broke PowerShell quoting → fixed by the parent: U+2018–U+201B are treated as `'`, U+201C–U+201E as special, and `=` is bare-safe. Tests added.
One correction pass. Re-review of the corrected diff found nothing new; the reviewer confirmed the `=` form against the real binary and PowerShell 5.1/7.
Parent verification after the fix: fmt and clippy clean, cargo test 50 + 1 passed, `--ignored` literarthur import passed.
Open item (not blocking): the calibrationPoints dx/dy layout is not checked against WPD's source; LiterArthur does not read these fields. Accepted.

## Blockers / Challenges

- **Minimal scratch base**: found by reading `crates/cli/src/digitise.rs`, `build/mod.rs` and `lib.rs` in LiterArthur, then probing in `.scratch/tests/2026-12-07__standalone-mvp/probe/`.
  - `digitise` needs only `tags.toml` plus `papers/<folder>/card.md` with a `key:` in its frontmatter.
  - `check --paper` also needs the card fields `title`, `authors`, `year`, `added`, `doi`, `tags` and `type`, a non-empty `[tags]` table holding the card's tag, `<folder>.lite.md` with a `<!-- page N -->` marker for each record page, and an `assets/` directory. Once the `.lite.md` exists, `digitise` also validates page markers against it.
  - The whole-base `check` would also need `INDEX.md`, `library.bib`, `records.sql` and `records.sqlite` (`literarthur build ...`). The test therefore runs `check --paper <folder> --json`. That runs every per-paper kind, including `records` (the digitised records matched against the copied file).
  - In the probe, editing a value in the copied file made `check --paper` report a `records` error, so the check really compares the records with the file.
- `cargo fmt` changed the layout of my new code only; no other file was touched.

## Commits

- 2bbb080 feat(core): WPD JSON export, digitise command line and literarthur import test (ticket 03)

## Time Spent

12m (ticket-start.js to ticket-complete.js)
