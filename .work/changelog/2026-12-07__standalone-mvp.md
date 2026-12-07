---
bump: minor
floor: minor
---
- New desktop app (Slint): open a PNG or JPEG figure, zoom and pan, and crop the view to the figure.
- Axis calibration with two points on X and two on Y, each axis linear or log10.
- Pick, drag and delete points in named datasets, one per curve, with each point's calibrated (x, y) shown live; undo and redo with Ctrl+Z / Ctrl+Y.
- Projects are saved as a `<name>.digiplot/` folder that holds a copy of the image, so work can be reopened later.
- LiterArthur metadata fields (paper, page, source, figure, type, x condition, units, note, snap-x), plus a ready-to-paste `literarthur digitise` command.
- Export to WebPlotDigitizer JSON that `literarthur digitise` imports unchanged; values are rounded to 6 significant digits, so the same project always gives the same file.
- Overlay PNG export (calibration points and picked curves drawn on the figure, with the values and a legend below) as verification evidence.
