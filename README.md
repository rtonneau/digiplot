# digiplot

A figure digitiser: load a figure image (a plot from a paper), calibrate its axes, pick the
points of each curve, and export them as data.

It works on its own. It is also meant to become the digitisation tool of
[LiterArthur](../../AICODE/LiterArthur), the research knowledge base, whose `literarthur digitise`
command imports digitised curves as records. What LiterArthur expects is in
[docs/literarthur-interface.md](docs/literarthur-interface.md).

Status: in development. The desktop app digitises a figure end to end: crop, calibrate, pick
points in named Datasets, fill in the LiterArthur metadata, export the JSON and the Overlay.

## Build

```
cargo build
cargo test
cargo run -p digiplot
cargo run -p digiplot -- path/to/figure.digiplot   # open a Project at start
```

## Using the app

- **File ▸ Open image…** takes a PNG or JPEG and asks where to create its Project folder
  (`<image name>.digiplot/`, holding `project.json` and a copy of the image), or uses the default
  Project folder set in **File ▸ Settings…**. **Open Project…** opens such a folder, **Open
  Recent** lists the last ten; **Save** writes it back. Settings (Loupe defaults, default Project
  folder, marker size) and the recent list are kept in `%LOCALAPPDATA%\digiplot\settings.json`. The window title marks unsaved changes with `*`.
- Mouse wheel: zoom at the cursor. Middle or right drag, or Space + drag: pan. **Fit** frames the
  image again.
- **Navigate**: left drag pans. A click on a Point or a Calibration cross selects it (Delete
  removes a selected Point, the arrow keys nudge it); a click on empty canvas deselects. Navigate
  never adds anything.
- **Crop**: drag a rectangle over the part of the figure to keep; the view then shows only that
  region. **Clear crop** removes it.
- **Calibrate**: click the image four times to place X1, X2, Y1 and Y2 in a row (Esc takes the
  last one back), then type the four values in the Calibration panel (Enter moves to the next)
  and **Apply**. Tick **x log10** / **y log10** for log axes. **Recalibrate** places all four
  again with the old values filled in; drag a cross to move just that point, or edit a value and
  Apply to change only the values.
- **Pick**: a click adds a Point to the active Dataset (the first click creates `dataset 1` if
  there is none); drag a Point to move it; right-click it, or select it and press Delete, to
  remove it. The Datasets panel adds, renames, deletes and selects Datasets; the point list shows
  the active Dataset's calibrated (x, y), sorted as exported.
- **Ctrl+Z** / **Ctrl+Y** (or Ctrl+Shift+Z), or **Undo** / **Redo**: undo and redo any change.
  Ctrl+S saves.
- **Metadata**: the fields `literarthur digitise` asks for. The panel shows the ready-to-paste
  command; **Copy command** puts it in the clipboard.
- **Export JSON** / **Export Overlay** write `<figure>.json` and `<figure>.overlay.png` into the
  Project folder (named after the figure name, else the Project name).

## Licence

digiplot is licensed MIT OR Apache-2.0.

digiplot's user interface is made with [Slint](https://slint.dev), used under the Slint
Royalty-free Desktop, Mobile, and Web Applications License (the attribution is in the app's
**About** dialog). `digiplot-core` does not depend on Slint.

## Layout

- `crates/digiplot-core`: the digitisation model (calibration, datasets, export), no UI.
- `crates/digiplot`: the standalone application.
