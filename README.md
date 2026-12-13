<p align="center">
  <img src="assets/brand/banner.png" alt="digiplot: figure digitiser" width="720">
</p>

<p align="center">
  <a href="#licence"><img alt="Licence: MIT OR Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-56D9CF?labelColor=10242E"></a>
  <img alt="Rust edition 2024" src="https://img.shields.io/badge/rust-edition%202024-FFB47B?labelColor=10242E">
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-79949D?labelColor=10242E">
  <a href="https://digiplot-seven.vercel.app/"><img alt="Try it in your browser" src="https://img.shields.io/badge/try%20it-in%20your%20browser-56D9CF?labelColor=10242E"></a>
  <img alt="Status: in development" src="https://img.shields.io/badge/status-in%20development-9CB3BC?labelColor=10242E">
</p>

# digiplot

**Turn a figure from a paper into data.** Load the image of a plot, calibrate its axes, pick or
auto-trace the points of each curve, and export them as JSON, CSV and an overlay image you can
check against the original.

**Try it now in your browser, nothing to install: <https://digiplot-seven.vercel.app/>**

digiplot works on its own. It is also the digitisation tool of
[Merlit](https://github.com/rtonneau/Merlit), the research knowledge base of scientific papers:
its Dashboard opens a figure in digiplot and imports the saved points as records
(`merlit figures import`). What the knowledge base expects is in
[docs/literarthur-interface.md](docs/literarthur-interface.md).

## Features

- **Calibrate** with two points on X and two on Y, each axis linear or log10. A shared origin and
  a rotation correction handle skewed or scanned plots.
- **Pick points** by hand, with a Loupe for precision, or **auto-trace** a curve from its colour
  (line or markers), with trace zones to keep a trace off legends and neighbouring curves.
- **One Dataset per curve**, each with its colour; the calibrated (x, y) of every Point is shown
  live.
- **Projects of several Figures**, in tabs, with drafts so a Figure is never lost. A Project is a
  plain folder (`<name>.digiplot/`) that holds a copy of the image and its JSON files.
- **Export** the points as JSON (the WebPlotDigitizer JSON subset that LiterArthur imports) or
  CSV, plus an **Overlay** PNG that draws the Points on the figure. The panel shows the
  ready-to-paste `literarthur digitise` command.
- **Undo and redo** for every change.
- **AI-assisted digitising** through an [MCP server](#ai-assistants-mcp): an agent can drive a
  window or work on Project folders without one.

## Build

Rust edition 2024 is required.

```
cargo build --release
cargo test
cargo run -p digiplot
cargo run -p digiplot -- path/to/figure.digiplot   # open a Project at start
```

On Windows the C runtime is linked statically (`.cargo/config.toml`), so `digiplot.exe` runs
without the Visual C++ redistributable. `cargo build --release --locked -p digiplot` builds the
exe exactly as released.

To share a version with colleagues (a ZIP with the exe, a START-HERE.txt and the licence
notices, in Teams), use `scripts/package-windows.ps1`: [docs/release.md](docs/release.md).

## Using the app

- **File > Open image...** takes a PNG or JPEG and asks where to create its Project folder
  (`<image name>.digiplot/`), or uses the default Project folder set in **File > Settings...**.
  **Open Project...** opens such a folder, **Open Recent** lists the last ten; **Save** writes it
  back. You can also drop an image or a Project folder on the window. The window title marks
  unsaved changes with `*`.
- Mouse wheel: zoom at the cursor. Middle or right drag, or Space + drag: pan. **Fit** (Figure panel) frames the
  image again.
- **Navigate**: left drag pans. A click on a Point or a Calibration cross selects it (Delete
  removes a selected Point, the arrow keys nudge it); a click on empty canvas deselects.
- **Crop** (Figure panel): drag a rectangle over the part of the figure to keep. **Clear crop**
  removes it.
- **Calibrate**: click the image four times to place X1, X2, Y1 and Y2 (Esc takes the last one
  back), type the four values in the Calibration panel and **Apply**. Tick **x log10** /
  **y log10** for log axes.
  **Snap**: with the **Grid** option on, a Calibration click or a drag of a cross snaps to the
  horizontal and vertical lines of the plot (ticks, light-grey gridlines, axis and frame lines)
  and to their crossings (Grid applies to Calibration only). A marker on the image and in the Loupe shows where the click will land
  (a ring on a crossing). The **Snap** toggle on the View toolbar is the main switch (on by
  default); hold **Alt** to place a point freely without turning it off. The **Grid**, **Lines**
  and **Markers** options next to it (also in Settings) choose what Snap pulls to; they are saved.
- **Pick**: a click adds a Point to the active Dataset; drag a Point to move it; right-click it,
  or select it and press Delete, to remove it. The Datasets panel adds, renames, deletes and
  selects Datasets.
  **Snap**: with Snap on, a click snaps to what the options allow. **Markers** (on by default):
  the centre of the Marker symbol (dot, circle, square, triangle) of the Dataset colour under the
  pointer. **Lines** (off by default): the centre line of the curve of that colour. A Marker
  symbol wins over a curve. **Grid** is for Calibration only and never moves a Point. A click
  that finds nothing of the Dataset colour (an empty area, a colour too far) adds nothing, and the
  status line says why. A marker on the image and in the Loupe shows where the Point will land (a
  square frame on a symbol, a smaller plain cross on a curve). A dragged Point is never snapped:
  it stays where it is dropped. The **Snap** toggle is the main switch; hold **Alt** to place a
  Point freely.
- **Trace**: fill the active Dataset from its colour, as a line or as markers.
- **Ctrl+Z** / **Ctrl+Y** (or Ctrl+Shift+Z): undo and redo. **Ctrl+S** saves.
- **Metadata**: the fields `literarthur digitise` asks for. **Copy command** puts the command in
  the clipboard.
- **Export JSON** / **Export Overlay** write `<figure>.json` and `<figure>.overlay.png` into the
  Project folder.
- The Export panel also has **Open Figure folder** (the Figure's folder in the Project),
  **Open export folder** (the last folder used by **Export all...** or **Export to...** in this
  tab) and **Export to...**: a dialog to choose JSON, CSV and Overlay, the CSV layout, the
  folder (type it or **Browse...**) and the base name; it asks before it overwrites a file.
- **Help > Shortcuts** lists the keyboard and mouse shortcuts.

Settings (Loupe defaults, default Project folder, marker size, trace defaults, **Reopen last tabs
at start**) and the recent list are kept in `%LOCALAPPDATA%\digiplot\settings.json`. The app
starts on an empty Start page; tick **Reopen last tabs at start** to get the tabs of the last
session back instead (off by default).

## AI assistants (MCP)

`digiplot-mcp` is an MCP server that lets an AI agent digitise a plot: view the image with a
labelled pixel grid, detect the axes, calibrate, trace the curves and write the Export. It runs
headless on Project folders, or drives an open window.

```
digiplot-mcp                          # headless
digiplot --control 7994               # window with a Control port...
digiplot-mcp --connect 7994           # ...and the server that drives it
```

Modes, tools and the agent workflow are in [docs/mcp.md](docs/mcp.md).

The same editor runs in the browser: [docs/web.md](docs/web.md).

## Workspace

| Crate | Role |
|---|---|
| `crates/digiplot-core` | Library: model, calibration, tracing, history and export. No UI dependency. |
| `crates/digiplot` | The desktop application (Slint). |
| `crates/digiplot-mcp` | The MCP server. |

## Licence

digiplot is licensed MIT OR Apache-2.0: [LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE). The released ZIP also holds `THIRD-PARTY-LICENSES.html`, the
licences of the crates it is built from, generated by cargo-about (`about.toml`, `about.hbs`).

digiplot's user interface is made with [Slint](https://slint.dev), used under the Slint
Royalty-free Desktop, Mobile, and Web Applications License (the attribution is in the app's
**About** dialog). `digiplot-core` does not depend on Slint.
