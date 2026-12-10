# Changelog

All notable changes to this project. Versions follow [semantic versioning](https://semver.org/).

## 1.0.0 (2026-12-10)

- Snap now helps picking Points too: in Pick mode a click or a Point drag lands on the centre of the nearest Marker symbol of the active Dataset colour (filled or open, even on a connecting line or with error bars), or else on the centre of a curve stroke of that colour; a hover marker shows where it will land (desktop canvas and Loupe, web canvas). The Snap toggle covers both modes; hold Alt to place freely.
- Pick mode no longer grabs another Dataset's Points: a click near one adds a Point to the active Dataset, and only the active Dataset's Points can be moved or right-click deleted (desktop and web). Navigate mode still selects any Dataset's Point.
- New: digiplot in the browser. The Web app runs entirely in your browser (current Chrome, Edge, Firefox and Safari) with no install, and nothing is uploaded. It offers the same digitising as the desktop app: Tabs, multi-figure Projects, crop, Calibration with Snap, Shared origin, Rotation correction and log axes, Datasets and Points, undo/redo, Loupe, Auto-trace with Trace zones and Image colours, metadata, and downloads of the WPD JSON, CSV, Overlay PNG and Export all zip. It has no MCP, agent features, Drafts or Recent Projects.
- New: Project file (`.digiplot.zip`), one file holding a whole Project. The desktop app can now Open Project file… (also by drop) and Save as Project file…, and the Web app saves and reopens Projects the same way, so work moves between the two.
- Desktop and Web exports stay byte-identical, so LiterArthur imports both the same way.
- Clear points: empty a Dataset's Points at once, after a confirmation; Undo brings them back (desktop and web; MCP `clear_points`).
- Snap's Markers option now snaps onto thin open circles whose anti-aliased outline has small gaps, and Auto-trace Markers finds them too.
- Marker list: Detect lists the Marker symbols of the active Dataset's colour in a new Markers view (Points | Markers toggle); remove false ones, add them as Points, select one to pan to it. The list is saved with the Dataset, and Snap uses it when present.
- Marker mode: draw a box around a Marker symbol that Detect missed to add it to the Marker list.
- MCP tools `detect_markers`, `list_markers`, `add_marker`, `remove_marker` and `markers_to_points`.
- A Pick click adds a Point only on a Marker symbol or curve of the Dataset colour; on an empty area or a far colour nothing is added and the status line says why (hold Alt to place freely).
- Grid snap now applies to Calibration only; it no longer moves Points.
- A dragged Point is no longer snapped: it stays where it is dropped, so a Point on a Marker symbol can be fine-tuned.
- Web app: the right panel is now a side bar like the desktop's (Project, Calibration, Datasets, Metadata, Export), with the Markers and Lines Snap options in the Datasets panel.
- Web app: an Eyedropper in the Datasets panel sets the Dataset colour from the image.
- Snap now has three options next to its toggle, also in Settings, desktop and web: Grid (lines and crossings of the plot, for Calibration and Points; on by default), Lines (curves of the Dataset colour; off by default) and Markers (Marker symbol centres of the Dataset colour; on by default). Points can now snap to Marker symbols without snapping to curves.
- With Lines on, the outline of an open Marker symbol (an empty circle) no longer pulls a Point onto its rim; a connecting line outside the symbol still snaps.
- Pick mode can snap Points onto gridlines and their crossings (Grid option), with a line or crossing preview.
- In Marker mode, a box with no pixel of the Dataset colour (a white background) no longer adds a marker; the status line says why, and the MCP `add_marker` tool returns an error.
- In Zone mode, Ctrl+drag paints Exclude and Shift+drag erases for that drag, whatever brush is chosen (brush, rectangle and circle).
- A new Figure side item holds Crop, Clear crop and Fit.
- One icon Toolbar on the web page and the desktop: Undo, Redo, Calibrate, the Navigate, Pick, Marker and Zone modes, a Snap magnet button whose ▾ opens Grid, Lines and Markers, and Save. Open Project file… moved to the web Project panel.
- The web page shows its build date in About and at the bottom of the Start page.

## 0.2.0 (2026-12-09)

- New `digiplot-mcp` MCP server: an AI agent can create or open a Project, view the image with a labelled pixel grid, detect axes and ticks, calibrate, add Datasets, trace or pick Points, set metadata, undo/redo and export (Export, Overlay and the `literarthur digitise` line). See `docs/mcp.md`.
- Live mode: start the window with `digiplot --control [<port>]` (default 7994) and `digiplot-mcp --connect [<port>]` drives it; each agent change is one undoable step in the window.
- Auto-trace in the Datasets panel: fill the active Dataset from its colour, along a line (at the snap-x values, else N points) or at marker centroids.
- In a Calibration run, a click snaps to the nearest detected tick; hold Alt to place it exactly where clicked.
- Save now asks before overwriting a `project.json` that another program changed on disk.
- A menu bar with File (Open image…, Open Project…, Open Recent, Save, Settings…, Quit), Edit (Undo, Redo) and Help (About). Open, Save and About move from the toolbar to the menu.
- Open Recent lists the last ten projects opened or created, newest first. A project that no longer opens is removed from the list.
- A Settings dialog sets the default loupe magnification and "Always show", a default project folder (Open image… then creates the project there without asking), and the marker size (S, M or L) on the canvas and in the loupe. It can also clear the recent list. Settings and the recent list are kept in `%LOCALAPPDATA%\digiplot\settings.json`.
- Calibration is now four clicks in a row (X1, X2, Y1, Y2; Esc takes the last one back), then the four values and one Apply, which is a single undo step. Recalibrate places all four again with the old values filled in. To fix one point, drag its cross; to change only the values, edit them and Apply. The X1/X2/Y1/Y2 slot buttons are gone.
- Navigate mode now selects: a click on a point or a calibration cross selects it (Delete removes a point, the arrow keys nudge it), and a click on empty canvas deselects. Navigate never adds anything.
- New desktop app (Slint): open a PNG or JPEG figure, zoom and pan, and crop the view to the figure.
- Axis calibration with two points on X and two on Y, each axis linear or log10.
- Pick, drag and delete points in named datasets, one per curve, with each point's calibrated (x, y) shown live; undo and redo with Ctrl+Z / Ctrl+Y.
- Projects are saved as a `<name>.digiplot/` folder that holds a copy of the image, so work can be reopened later.
- LiterArthur metadata fields (paper, page, source, figure, type, x condition, units, note, snap-x), plus a ready-to-paste `literarthur digitise` command.
- Export to WebPlotDigitizer JSON that `literarthur digitise` imports unchanged; values are rounded to 6 significant digits, so the same project always gives the same file.
- Overlay PNG export (calibration points and picked curves drawn on the figure, with the values and a legend below) as verification evidence.
- Optional rotation correction for the calibration ("Correct rotation" in the Calibration panel): reads slightly rotated or skewed scans correctly. It is off by default, so existing projects export the same values.
- Each dataset keeps its own colour. You can pick it from presets, type it as `#rrggbb`, choose one of the colours found in the image, or take it with an eyedropper. The colour appears on the canvas and in the overlay, and the export writes it as WebPlotDigitizer's `colorRGB`.
- A new dataset starts with a curve colour taken from the image when one is available.
- A floating loupe magnifies the area around the cursor while calibrating and picking (off, 2×, 4× or 8×; "Always show" turns it on in every mode).
- The arrow keys move the selected point or calibration point by one screen pixel, or ten with Shift, and Ctrl+Z undoes a whole run of moves at once.
- Line Auto-trace follows a curve's hidden stretches: where its colour is covered by another Dataset's curve drawn on top (a measured curve under a simulation on their common rise, for example), the trace runs along that curve and keeps to its own colour wherever it shows, so the curve is traced end to end. The trace message names the curves followed.
- New "Follow other curves where hidden" checkbox in the Trace control and in Settings (on by default, stored as `trace_follow_hidden`), and a `follow_hidden` argument of the MCP `auto_trace` tool; turn it off to trace the colour alone.
- Line Auto-trace follows a curve through markers of the same colour sitting on it, and through steep stretches, instead of stopping where the line meets a marker (#3).
- Line sampling: a Line trace's N Points are now spread evenly along the curve by default, so steep stretches get as many Points as flat ones; choose "Even in x" beside N or in Settings for the old spacing. MCP: `auto_trace` takes `sampling` (`along_curve`, the default, or `even_x`).
- Auto-trace no longer cuts curves short on figures with a light-grey frame: a dark coloured curve (for example dark green) is no longer taken for an axis, so the whole curve is searched.
- digiplot has an icon: it shows on digiplot.exe (Windows), in the window and in the About dialog.
- Brand colours in the dark scheme: a deep navy background, teal accent and selection, and amber highlights for selected Points, the Crop outline and pending Calibration crosses. The std widgets and the light scheme keep their native look.
- A new README with the banner, feature tour and MCP section; the brand kit is in `assets/brand/`.
- Open several Projects at once as tabs; `+` opens a Start page, tabs that don't fit are listed under ▾, and the open tabs come back after a restart.
- Paste an image with Ctrl+V, or drop PNG/JPEG files and `.digiplot` folders on the window, to create or open Projects.
- Paint Trace zones per Dataset (green include, red exclude, eraser) to steer Auto-trace toward or away from parts of the image.
- Auto-trace compares colours by CIELAB ΔE by default, so close shades of a curve's colour are found; each Dataset has its own metric (ΔE or RGB) and tolerance slider, with defaults in Settings ▸ Auto-trace.
- The Metadata panel is hidden behind View ▸ Metadata, and the Loupe controls moved to a toolbar under the menu bar.
- MCP: agents can list the window's tabs and act on a named Project, add or clear Trace zones, and pass `metric` to `auto_trace`. Breaking: `tolerance` now means ΔE unless `metric` is `rgb`; run `digiplot-mcp` and the window from the same build.
- A Project can hold several Figures, each in its own folder under `figures/`. The Project view shows them as a tree, with Add, Rename and Remove Figure and a new Project menu.
- Shared metadata (Paper, Source, Record type, X condition, units) is copied into each new Figure. Changing it offers to update the Figures that still hold the old value.
- Project format 2: an older Project opens as before and is converted at its next Save, which keeps a `project.v1.json` backup. Exports are unchanged.
- New Projects start as Drafts in `%LOCALAPPDATA%\digiplot\drafts`, saved after every change. The first Save moves the Draft where you choose. Closing a Draft asks Save, Keep draft or Discard.
- The right side has a vertical toolbar (Project, Calibration, Datasets, Metadata, Export) that shows one panel at a time. Clicking the open item collapses it.
- CSV export in long (`dataset,x,y`) or WPD layout, and Export all, which writes every Figure's JSON, CSV and Overlay into one folder.
- An "X1 = Y1" (shared origin) Calibration option puts X1 and Y1 on one pixel, so a Calibration run takes three clicks.
- The pointer position is shown next to the mode buttons, in pixels and, once calibrated, in data values.
- Help ▸ Report a bug opens a prefilled GitHub issue.
- MCP: every tool takes an optional `figure`. New tools: `list_figures`, `add_figure`, `export_csv`, `export_all` and `set_shared_origin`.
- An Export named `figure` or `project` is now written as `figure-export.json` (or `project-export.json`), so it cannot overwrite the Project's own files.
- Windows release package: `scripts/package-windows.ps1` builds `digiplot-<version>-windows-x64.zip` (the exe, a French/English START-HERE.txt and the licence notices) with a `Release notes.txt`, and can publish them to a shared folder such as Teams and to the GitHub Release.
- `digiplot.exe` now links the C runtime statically, so it runs on Windows PCs without the Visual C++ redistributable.
- Licence files `LICENSE-MIT` and `LICENSE-APACHE`, and a generated `THIRD-PARTY-LICENSES.html` listing the licences of every bundled component.
- digiplot now starts on an empty Start page. To get the last run's tabs back at start, tick the new **Reopen last tabs at start** setting (File > Settings, off by default).
- Export panel: **Open Figure folder** shows the Figure's folder in Explorer, and **Open export folder** shows the last folder used by Export all… or Export to….
- **Export to…**: export the current Figure as JSON, CSV and/or Overlay into any folder under a base name you choose. It asks before overwriting existing files.
- Calibration **Snap**: Calibration clicks and cross drags now snap to the horizontal and vertical lines of the plot (ticks, light-grey gridlines, axis and frame lines) and to their crossings. Before, they snapped only to ticks on the axis.
  - A marker on the image and in the Loupe shows where the click will land, with a ring on a crossing.
  - Turn it off with the **Snap** toggle on the View toolbar, or hold Alt to place a point freely.
- **Help > Shortcuts** lists the keyboard and mouse shortcuts.
