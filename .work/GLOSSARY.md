# digiplot glossary

digiplot reads numbers off a plot image: the user calibrates its axes, picks the points of each curve, and exports them in the WebPlotDigitizer JSON subset that LiterArthur imports as records.

<!-- Format adapted from mattpocock-skills' domain-modeling (GLOSSARY-FORMAT.md): https://github.com/mattpocock/skills.git -->

<!--
How to add a term (the moment it is resolved, not in a batch at the end):

**Term**:
One or two sentences: what it IS, not what it does.
_Avoid_: the other words people use for it

- Be opinionated: one word per concept; list the others under _Avoid_.
- Only terms specific to this project. General programming concepts and
  implementation details don't belong here: this is a glossary, not a spec.
- Group terms under "### <area>" subheadings once natural clusters emerge.
-->

## Language

**Project**:
A folder `<name>.digiplot/` holding `project.json` (the shared metadata and the list of Figures) and one subfolder per Figure: the unit of work that is saved, reopened and shown in one Tab.
_Avoid_: document, session, workspace

**Figure**:
One plot image inside a Project, in its own subfolder under `figures/`, with its own Crop region, Calibration, Datasets, metadata and Export; a format-1 Project opens as a one-Figure Project.
_Avoid_: plot, page, image (for the stored object)

**Draft**:
A Project not saved by the user yet, kept in `%LOCALAPPDATA%\digiplot\drafts\` and written on every change; its first Save moves and renames it where the user chooses.
_Avoid_: untitled, temp project, autosave

**Shared metadata**:
The Project-level metadata defaults (Paper, Source, Record type, X condition, X unit, Y unit) copied into each new Figure, which then owns its copy.
_Avoid_: global metadata, inherited metadata

**Shared origin**:
A per-Figure Calibration setting where X1 and Y1 share one pixel position (often the plot origin) but keep their own typed values, so a Calibration run takes three clicks.
_Avoid_: origin point, merged X1/Y1

**Crop region**:
A rectangle on the source image that limits the view and the Overlay; every pixel coordinate stays in the full image's space.
_Avoid_: cropped image

**Calibration**:
The mapping from image pixels to data values: two Calibration points on X and two on Y, each axis linear or log10; without Rotation correction, x reads only the pixel x of X1/X2 and y only the pixel y of Y1/Y2.
_Avoid_: axes (except in the WPD format's `axesColl`), scale

**Calibration point**:
One of the four points X1, X2, Y1, Y2: a pixel position and the data value the user typed for it.
_Avoid_: anchor, reference point

**Calibration run**:
The four clicks that place X1, X2, Y1 and Y2 in that order, then one Apply of their four typed values; until Apply the placed positions are pending and not in the Project.
_Avoid_: calibration wizard, calibration sequence

**Snap**:
Moving a Calibration click (or a dragged Calibration cross), or in Pick mode a click, onto a target in the image chosen by the enabled Snap options; the main switch is the magnet button of the Toolbar (its ▾ panel holds the Snap options), on by default, Alt held places freely. With Snap on, a Pick click that finds no Marker symbol or curve of the Dataset colour adds nothing; a dragged Point is never snapped, it stays where it is dropped.
_Avoid_: magnet, auto-place, tick snap (the narrower axis-only snap it replaces)

**Snap option**:
One of the three targets the Snap may use, each turned on separately under it: Grid (horizontal and vertical lines of any colour and their crossings: Calibration only, default on), Lines (centre line of a curve stroke of the active Dataset colour, skipping Marker symbol outlines: Points only, default off), Markers (centre of a Marker symbol of the Dataset colour, taken from the Dataset's Marker list when it has one: Points only, default on); for a Point, Markers is tried first, then Lines.
_Avoid_: snap mode, snap target, snap filter

**Marker symbol**:
One small shape drawn in the figure to mark a data value (a dot, circle, square, triangle, filled or open), possibly crossed by a connecting line or error bars; what a Point is placed on, never the Point itself.
_Avoid_: marker (alone), symbol, glyph

**Marker list**:
A Dataset's reviewed list of the Marker symbols of its colour, saved in the Project: the detected ones (rebuilt by Detect), the boxed ones (added by drawing a box in Marker mode; a box with no pixel of the Dataset colour adds nothing), and the removed positions that Detect must not bring back; when present, it is what Snap's Markers option snaps onto (ADR 0013).
_Avoid_: detections, marker table, symbol list

**Export folder**:
The folder last chosen in a tab by Export all… or Export to…, which Open export folder opens; Export JSON, CSV and Overlay always write into the Figure's own folder instead.
_Avoid_: output folder, destination (except inside the Export to… dialog)

**Recent Projects**:
The ten Project folders opened or created most recently, newest first, kept per user with the Settings, outside every Project.
_Avoid_: history (that is undo/redo), MRU

**Dataset**:
The picked Points of one curve, under one name that becomes the record text in LiterArthur (species, reaction or particle).
_Avoid_: series, curve (for the stored object)

**Rotation correction**:
A per-Project Calibration setting (off by default) that uses both pixel coordinates of all four Calibration points, so a rotated or skewed scan still maps right.
_Avoid_: deskew, rotation mode

**Dataset colour**:
The RGB colour of a Dataset, stored in the Project and used on the canvas, the Overlay and the Export's `colorRGB`.
_Avoid_: series colour, marker colour

**Image colour**:
A distinct, non-grey colour found in the Crop region (or the whole image), offered as a Dataset colour suggestion.
_Avoid_: palette (that is digiplot's own fixed colours)

**Loupe**:
A floating magnifier that follows the cursor over the canvas and shows the image, Points and Calibration points around it at 2×, 4× or 8× the view.
_Avoid_: zoom view, magnifier window

**Toolbar**:
The one row of buttons above the canvas: Undo, Redo, Calibrate, the Navigate, Pick, Marker and Zone modes, Snap with its ▾ panel, and Save; the same on the web page and the desktop. Crop, Clear crop and Fit are in the Figure side panel instead.
_Avoid_: nav bar, mode bar, View toolbar

**Tab**:
One open Project in the window, with its own Save, undo/redo and dirty mark; an empty tab shows the Start page.
_Avoid_: document, page

**Start page**:
What an empty tab shows: a drop zone, Open image, Paste, Open Project and Recent Projects; opening from it fills that tab.
_Avoid_: welcome screen, home

**Trace zone**:
A region painted on the image for one Dataset, either include (green: Auto-trace searches only there) or exclude (red: never searched, even over include); saved in the Project as ordered stamps (brush strokes, rectangles, circles; include, exclude or erase). In Zone mode a drag paints with the brush chosen in the Trace zone panel (Include by default); Ctrl+drag excludes and Shift+drag erases, for that drag only.
_Avoid_: mask, area, region of interest

**Colour metric**:
How Auto-trace measures the distance from a pixel to the Dataset colour: CIELAB ΔE (the default) or RGB distance; each Dataset stores its metric with its tolerance.
_Avoid_: colour mode, matching mode

**Point**:
A pixel position picked on a curve; its (x, y) value is always computed from the Calibration, never stored.
_Avoid_: marker, sample

**Export**:
The WPD JSON file a Project writes for `literarthur digitise`, named after the figure.
_Avoid_: output, result file

**Overlay**:
A PNG of the image (Crop region if set) with the Calibration points and the Points drawn on it: the verification evidence a human compares with the PDF figure.
_Avoid_: preview, screenshot

**Web app**:
The browser version of digiplot for human users, hosted as static files on Vercel: a TypeScript UI over digiplot-core in WASM, with no MCP, Control port, Agent view, Drafts or Recent Projects.
_Avoid_: web version, online digiplot, wasm build (for the product)

**Project file**:
A `.digiplot.zip` holding exactly a Project folder's contents; the Web app's only way to save and reopen a Project, which the desktop app also opens and saves.
_Avoid_: project archive, bundle, web project

### AI assistance

**Operation**:
One Project change an agent can ask for (crop, set a Calibration point, add a Dataset, add or move a Point, Auto-trace, set metadata…), with the same meaning headless and live.
_Avoid_: command (that is a keyboard shortcut in the UI), action (that is a canvas release result)

**Headless mode**:
`digiplot-mcp` working on Project folders with no window; every change is saved to `project.json` at once.
_Avoid_: offline mode, batch mode

**Live mode**:
`digiplot-mcp` attached to a running GUI through its Control port; each Operation is one undoable step in the window, saved like a user's edit.
_Avoid_: remote mode, attached mode

**Control port**:
The local TCP port (127.0.0.1, default 7994) a GUI started with `digiplot --control <port>` listens on for Operations.
_Avoid_: socket, API port

**Auto-trace**:
Filling a Dataset with Points found from its Dataset colour: along a line (sampled at the snap-x values, else N points even in data x) or at the centroids of marker symbols; it replaces the Dataset's Points in one undo step.
_Avoid_: auto-digitise, extract, detect curve

**Axis detection**:
Finding the plot frame's axis lines and their tick marks, so a Calibration point is placed on a tick pixel instead of a guess.
_Avoid_: auto-calibration (the values still come from the labels)

**Agent view**:
A PNG of a region of the image at a chosen zoom, with a labelled pixel grid and the current Calibration points and Points, returned to an agent so it can see where things are.
_Avoid_: screenshot, View (that is the canvas's pan and zoom in the UI), Overlay (that is the verification evidence)

**Line sampling**:
Where a Line Auto-trace without snap-x values puts its N Points: even along the curve (the default: equal on-screen length between Points, so a steep stretch gets as many as a flat one) or even in data x (log-even on a log x axis); an app setting next to N.
_Avoid_: spacing, distribution, resampling

**Hidden stretch**:
A stretch of a Dataset's curve covered by another Dataset's curve drawn on top of it, so none of its own colour shows; a Line Auto-trace that follows hidden stretches reads it along the covering curve, and keeps to its own colour wherever that shows.
_Avoid_: occlusion gap, overlap

**Package**:
The ZIP colleagues download, `digiplot-<version>-windows-x64.zip`: `digiplot.exe`, START-HERE.txt and the licence notices, built from the commit tagged `v<version>`; it is published next to that version's Release notes.txt.
_Avoid_: bundle, installer, distribution
