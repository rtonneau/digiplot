# LiterArthur interface

What LiterArthur (`${DEV_DIR}/AICODE/LiterArthur`) needs from digiplot, as of 2026-12-07. The
source of truth is LiterArthur itself: its `AGENTS.md` (section Records), the importer
`crates/core/src/digitise.rs` and the command `crates/cli/src/digitise.rs`. Re-check them before
building on this page.

## Today's workflow (without digiplot)

1. `literarthur page <Key> <N> --png [--si]` prints the PDF path in the PDF store and the page
   index, and renders the page to a PNG in the OS temp directory.
2. The user digitises the figure in WebPlotDigitizer (WPD): calibrate the axes, pick the points
   of each curve (one dataset per curve), File > Export JSON.
3. `literarthur digitise <folder|Key> <figure.json|.csv> --page N --type <kind> --x <condition>
   --x-unit U --y-unit U [--figure "Fig. 35"] [--source si] [--dataset NAME]
   [--species|--reaction|--particle TEXT] [--note TEXT] [--snap-x X]...`
   copies the export to `papers/<folder>/digitised/` (tracked, never edited by hand) and appends
   one record per point to the paper's `records.yaml`. Repeating an import adds nothing.
4. `literarthur build db`, `literarthur check`.
5. A human compares the WPD calibration overlay (axis points, then the curve) with the figure on
   the PDF page; only then is the record's `verified` set. An agent never sets it from the JSON.

digiplot replaces step 2, and later may drive steps 1 and 3.

## The export LiterArthur reads (contract)

The WPD JSON subset below; nothing else of the file is interpreted:

```text
{ "axesColl":    [ {...} ],                          at least one: proves calibration
  "datasetColl": [ { "name": "OH",                   dataset name = curve (default species/reaction text)
                     "data": [ { "value": [x, y] },  calibrated data values, 2 finite numbers
                               ... ] } ] }
```

- Each dataset also carries WPD's `"colorRGB": [r, g, b, 255]` (its display colour in digiplot).
  The importer ignores it; it is there so the file stays a faithful WPD export.
- A file without a non-empty `axesColl` is refused (points would be pixels, not values).
- A point whose `value` is not two finite numbers is refused; an empty dataset is skipped.
- The CSV alternative (WPD's multi-dataset layout: names row, `X,Y,...` row, points) carries no
  calibration, so the user must keep calibration evidence next to it. Prefer JSON.
- Values are in the figure's own units, no conversion. x becomes a record condition (`dose`,
  `dose_rate`, `dpp`, `pulse_length`, `frequency`, `o2`, `ph`, `temperature`, `time`); y is the
  quantity of the record type (`gvalue` -> `g`, `rate` -> `k`, `beam` -> `energy`,
  `amount` -> `amount`).

`literarthur check` later re-reads the file: each digitised record must match a point of it, with
a relative tolerance of 1e-6 on the value and x equal or within 1 % of the file's x range
(room for `--snap-x`). So the exported numbers must be stable: re-exporting the same project must
give the same values.

To stay importable without any LiterArthur change, digiplot's first export target is exactly
this subset (a real WPD-shaped `axesColl` entry is the safe choice).

## Where digiplot writes the Export

Since 2026-12-08 a Project holds several Figures, one per plot image of a paper. Its folder is
format 2 (`.work/adr/0008-project-format-2-figure-subfolders.md`):

```text
<name>.digiplot/
  project.json              the Project: name, Shared metadata, the Figures in order
  figures/<slug>/           one folder per Figure
    figure.json             its Crop region, Calibration, Datasets and Metadata
    image.png | image.jpg   its image copy
    <export>.json           its Export: the WPD JSON above
    <export>.overlay.png    its Overlay: the verification evidence
```

- The Export is still one file per Figure, and it is unchanged: the same WPD subset, the same
  bytes for the same Figure, and the same name (`<export>` is the slug of the metadata figure
  name, else of the Figure). Only its folder moved, from the Project folder to
  `figures/<slug>/`. The `literarthur digitise` line digiplot prints carries the new path.
- LiterArthur reads only the Export, never `project.json` or `figure.json`.
- A format-1 folder (one image, its Export beside `project.json`) opens as a Project of one
  Figure and is migrated at its next save: its Exports move into `figures/<slug>/` unchanged, and
  its old `project.json` stays as `project.v1.json`. Exporting it again gives the same bytes.
- An Export is never named `figure` or `project` (it would overwrite `figure.json`, or the
  `project.json` of a format-1 folder): such a name gets `-export` added (`figure-export.json`).

## What digiplot should provide for the base

- **Input:** a page image (the PNG of `literarthur page --png`), or an image file; crop to the
  figure.
- **Calibration:** linear and log axes; the four axis points kept in the export.
- **Datasets:** one per curve, named as the record text will be (species, reaction, particle).
- **Metadata LiterArthur will ask for** (keep them in the project so a later hand-off needs no
  retyping): paper key or folder, PDF page index, `source` (`main` or `si`), figure name
  (e.g. `Fig. 35`), record type, x condition and unit, y unit, read-off uncertainty (goes in
  `note`), nominal x values to snap to.
- **Verification evidence:** an overlay image (calibration points and picked curve drawn on the
  figure), which the human compares with the PDF page before `verified` is set.

## Connection options (not decided)

To settle in a gps grill when the hand-off is designed:

1. **File hand-off:** digiplot writes the WPD JSON; the user or an agent runs
   `literarthur digitise`. Works today.
2. **digiplot calls the CLI:** digiplot runs `literarthur page` and `literarthur digitise` itself
   (binary found through `$LITERARTHUR_BIN` or `PATH`, as LiterArthur's own tools do).
3. **Dashboard link:** LiterArthur's Dashboard (MCP server `literarthur`) opens digiplot on a
   figure and receives the export.
4. **Library:** LiterArthur links `digiplot-core` (both are Rust), e.g. for a native
   digitising view; this is why the model has no UI dependency.

## LiterArthur rules that bind digiplot

- digiplot never writes into the base's files directly; all writes go through `literarthur`.
- The `digitised/` copy is never edited by hand; a changed export is a new import (`--force`).
- `verified` is a human decision made against the PDF page.
- Record IDs are LiterArthur's: never reused, assigned by the importer.
