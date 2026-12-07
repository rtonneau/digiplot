# digiplot

A figure digitiser: load a figure image (a plot from a paper), calibrate its axes, pick the
points of each curve, and export them as data.

It works on its own. It is also meant to become the digitisation tool of
[LiterArthur](../../AICODE/LiterArthur), the research knowledge base, whose `literarthur digitise`
command imports digitised curves as records. What LiterArthur expects is in
[docs/literarthur-interface.md](docs/literarthur-interface.md).

Status: in development. The core (calibration, datasets, Project folders, Export, Overlay) is
done; the desktop app opens an image or a Project, zooms, pans and crops. Calibrating and picking
points in the app come next.

## Build

```
cargo build
cargo test
cargo run -p digiplot
cargo run -p digiplot -- path/to/figure.digiplot   # open a Project at start
```

## Using the app

- **Open image…** takes a PNG or JPEG and asks where to create its Project folder
  (`<image name>.digiplot/`, holding `project.json` and a copy of the image). **Open Project…**
  opens such a folder; **Save** writes it back. The window title marks unsaved changes with `*`.
- Mouse wheel: zoom at the cursor. Middle or right drag, or Space + drag: pan. **Fit** frames the
  image again.
- **Crop**: drag a rectangle over the part of the figure to keep; the view then shows only that
  region. **Clear crop** removes it.

## Licence

digiplot is licensed MIT OR Apache-2.0.

digiplot's user interface is made with [Slint](https://slint.dev), used under the Slint
Royalty-free Desktop, Mobile, and Web Applications License (the attribution is in the app's
**About** dialog). `digiplot-core` does not depend on Slint.

## Layout

- `crates/digiplot-core`: the digitisation model (calibration, datasets, export), no UI.
- `crates/digiplot`: the standalone application.
