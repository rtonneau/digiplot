# Session: standalone-mvp

**Date:** 2026-12-07T12:11:30.023Z
**Status:** Grill phase complete

## Problem Statement

digiplot is still an empty Rust workspace skeleton. Today LiterArthur's digitised records depend on WebPlotDigitizer (WPD) used by hand. This session builds the first working standalone desktop digitiser: open a figure image, crop, calibrate linear/log10 axes, pick points in named Datasets, save and reopen a Project, export the WPD JSON subset that `literarthur digitise` imports unchanged, and export an Overlay PNG as verification evidence.

## Context & Constraints

- **Current behavior:** `crates/digiplot-core` holds only `VERSION`; `crates/digiplot` prints the version. LiterArthur's workflow uses WPD for step 2 (see `docs/literarthur-interface.md`).
- **Pain point:** no digitiser of our own: WPD is external, its calibration evidence is not kept next to the work, and LiterArthur metadata must be retyped at import.
- **Dependencies:** the LiterArthur importer (`crates/core/src/digitise.rs` there) reads only `axesColl` (non-empty), `datasetColl[].name` (unique, non-blank) and `data[].value` (two finite numbers); JSON integers become integer records. `literarthur --root <dir>` points it at any base (a base = a folder with `papers/` and `tags.toml`). Nothing changes on the LiterArthur side; digiplot never writes into a LiterArthur repository.
- **Tech stack:** Rust edition 2024 workspace. `digiplot-core`: serde/serde_json, `image` (PNG/JPEG load, Overlay rendering), no UI dependency, MIT OR Apache-2.0. `digiplot`: Slint UI (Royalty-free licence, attribution in the app, ADR 0001), native file dialogs (rfd).

## Success Metrics

- A user can open a PNG/JPEG, set a Crop region, calibrate X1/X2/Y1/Y2 (linear or log10 per axis), pick, move and delete Points in several named Datasets, see each Point's calibrated (x, y), undo/redo, save the Project and reopen it with everything restored.
- The Export (`<figure-slug>.json`) is a WPD 4.x-shaped file; re-exporting the same Project gives byte-identical output; values are rounded to 6 significant digits and always written as floats; Points are sorted by x (ties in pick order).
- A committed fixture Export is imported by the real `literarthur --root <tmp> digitise …` into a scratch base in a temp directory, adding one record per point, via an `#[ignore]` integration test run with `cargo test -- --ignored`.
- The Overlay PNG (`<figure-slug>.overlay.png`) shows the cropped image with labelled Calibration points, each Dataset's markers and polyline in its own colour, and a legend.
- `digiplot-core` has unit tests for calibration round trips, log axes, export shape, stable re-export, save/reopen and undo; `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass.

## Architecture & Approach

- **Crates.** `digiplot-core` holds the whole model: Project, Crop region, Calibration, Datasets/Points, metadata, undo/redo, Export, Overlay rendering, project file I/O. `digiplot` is only the Slint UI over it, so LiterArthur can later link the core or call the binary.
- **Project** (ADR 0002): a folder `<name>.digiplot/` with `project.json`, a copy of the source image, and the exports; its location is chosen in a Save dialog. Opening a PNG/JPEG starts a new Project. The Crop region is a stored rectangle; all pixel coordinates stay in the full image's space.
- **Calibration:** four Calibration points X1, X2, Y1, Y2, each a pixel position plus a typed value; each axis linear or log10 (log refuses values ≤ 0); no rotation or skew, so x maps from the X points' pixel x only and y from the Y points' pixel y only. One Calibration per Project.
- **Datasets and Points:** Datasets have unique, non-blank names (the record text: species, reaction or particle). Points are stored as pixels; their values are always computed from the Calibration. Undo/redo (Ctrl+Z / Ctrl+Y) over Project snapshots, in core.
- **Metadata** (all optional, kept for a later hand-off): paper key/folder, page index, source (`main`|`si`), figure name, record type (`amount`|`beam`|`gvalue`|`rate`), x condition (LiterArthur's 9 conditions), x unit, y unit, read-off uncertainty note, snap-x values. Enum fields only take LiterArthur's values. The UI shows a ready-to-paste `literarthur digitise …` command line built in core.
- **Export:** WPD 4.x shape: `axesColl` with one `XYAxes` entry (`calibrationPoints` ×4 with px/py/dx/dy, `isLogX`, `isLogY`), `datasetColl` entries with `name`, `axesName`, pixel `x`/`y` and `value`. Values rounded to 6 significant digits, always floats (ADR 0003). Named from the slug of the figure name (`Fig. 35` → `fig-35.json`), else the Project name.
- **Overlay:** `<slug>.overlay.png` rendered in core: image (Crop region if set), labelled Calibration points, each Dataset's markers and polyline in its colour, a legend.
- **End-to-end test:** a committed fixture Export plus an `#[ignore]` Rust integration test that creates a scratch base (`papers/<folder>/`, `tags.toml`) in a temp directory and runs `literarthur --root <tmp> digitise …` (binary from `$LITERARTHUR_BIN`, else PATH); it fails loudly if the binary is missing.

## Assumptions & Trade-offs

- Slint (over egui) for a more polished UI; the image canvas with markers, pan and zoom is custom-built in Slint. Its Royalty-free licence requires an attribution in the app.
- Rounding to 6 significant digits trades exactness for readable, stable files; far finer than read-off accuracy.
- Writing integers as floats keeps record types stable in LiterArthur.
- NOT doing: automatic curve extraction, any LiterArthur connection beyond the file hand-off (no calling `literarthur` from digiplot, no writing into LiterArthur, no MCP or Dashboard link), axis rotation and skew, CSV export, several Calibrations per Project.

## Open Questions

- Exact Slint canvas technique for pan/zoom and hit-testing (an implementation choice settled in the tickets).
- Which minimal card or files `literarthur digitise` needs in a scratch paper folder beyond `papers/<folder>/` and `tags.toml` (checked when writing the integration test).

## Notes

- Glossary: `.work/GLOSSARY.md` (Project, Crop region, Calibration, Calibration point, Dataset, Point, Export, Overlay). ADRs 0001–0003 in `.work/adr/`.
- The `literarthur` binary is installed on this machine (`D:/DEV/RUST/.cargo/bin/literarthur`).
