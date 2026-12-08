# digiplot-mcp

An MCP server that lets an AI agent digitise a plot with digiplot: view the image, find the axes,
calibrate, trace the curves, and write the Export that LiterArthur imports. The tools are the
same in both modes; each one is an Operation or a query on the current Project. Design:
`.work/adr/0005-mcp-server-headless-and-live.md`.

## Modes

**Headless mode** works on Project folders (`<name>.digiplot`, holding `project.json` and the
image), with no window.

- Every change is saved to `project.json` at once. Undo and redo work while the server runs.
- A change is refused if `project.json` changed on disk (the Project is probably open in the
  window). Drive the window instead (Live mode), or call `open_project` again to reload.

```text
digiplot-mcp
digiplot-mcp --project <folder>.digiplot
```

**Live mode** drives an open digiplot window through its Control port.

- Each Operation is one undoable step in the window; the user can take it back with Ctrl+Z.
- The Project becomes unsaved until the `save` tool or the user saves.
- The window holds its Projects in tabs. `list_tabs` shows them (`folder`, `name`, `active`,
  `dirty`; a tab with no Project, the Start page, is not listed). Every tool that works on a
  Project takes an optional `project`, the folder of the tab to act on:
  - Without `project`, a tool acts on the active tab, the one the user is on. A client that never
    sends `project` works as before.
  - With `project`, the tool acts on that tab's Project and its History, without showing the tab:
    the user keeps looking at theirs while the agent edits another, and the tab's `*` mark in the
    strip shows the change. Ctrl+Z takes the change back once the user shows that tab.
  - A `project` that no open tab holds is an error that lists the open tabs.
  - `open_project` and `new_project` are different: they open a tab like the user's Open does
    (they fill an empty tab, else add one, and a Project that is open already is just shown) and
    make it the active tab, so they never replace unsaved changes.
- The user may edit at the same time, so read `project_state` again before relying on indices.

```text
digiplot --control 7994 [<folder>.digiplot]
digiplot-mcp --connect 7994
```

The port is optional in both commands (default 7994). `--project` is for Headless mode only.

In Headless mode the Projects opened by the server play the part of the tabs: `list_tabs` lists
them (the current one is `active`, `dirty` is never set) and `project` names one of them, which a
tool then acts on without making it current.

The Control port listens on 127.0.0.1 only, with no authentication, and serves one client at a
time. A client must open with `hello`; a first request of another kind, or a line that is not a
request, gets an error reply and the connection is closed.

The Control port protocol is one JSON object per line (ADR 0005). The requests that act on a
Project (`state`, `apply`, `view`, `detect_axes`, `image_colours`, `undo`, `redo`, `save`,
`export`) carry an optional `project` (a folder; left out of the line when none, so a window
older than the field reads them), and `{"request": "list_tabs"}` is answered by
`{"tabs": [{"folder": ..., "name": ..., "active": ..., "dirty": ...}]}`. The `hello` handshake and
`protocol` version are unchanged.

Run `digiplot-mcp` and the window from the same build. A window built before `project` existed
cannot be relied on to refuse it: it ignores `project` on `state`, `undo`, `redo`, `save` and
`export` and acts on its active tab instead. Mixed builds are not supported.

## MCP client configuration

```json
{
  "mcpServers": {
    "digiplot": {
      "command": "<path-to>/digiplot-mcp.exe",
      "args": []
    }
  }
}
```

For Live mode use `"args": ["--connect", "7994"]`; for a given folder,
`"args": ["--project", "<path-to>/<name>.digiplot"]`.

## Tools

| Tool | What it does |
|---|---|
| `new_project` | Create a Project from a PNG or JPEG image inside a parent folder; make it current. |
| `open_project` | Open a Project folder; make it current. |
| `list_tabs` | The open Projects (Live mode: the window's tabs): `folder`, `name`, `active`, `dirty`. |
| `project_state` | The current Project: Crop region, Calibration, datasets and points, metadata, undo/redo. |
| `view` | The Agent view: a PNG of a region with a labelled pixel grid, Calibration points and points drawn; optional `zones_of` tints a dataset's trace zones. |
| `set_crop` | Set the Crop region to the figure, or remove it with `clear`. |
| `detect_axes` | Axis detection: axis lines and tick pixel positions. |
| `set_calibration` | Calibrate with two x ticks and two y ticks (pixel and label value), optional log10 scales. |
| `set_rotation_correction` | Map pixels with all four Calibration points, for a rotated or skewed scan. |
| `add_dataset` | Add an empty dataset (one per curve) with its colour. |
| `rename_dataset` | Rename a dataset. |
| `recolour_dataset` | Change a dataset's colour. |
| `remove_dataset` | Remove a dataset with its points. |
| `image_colours` | The saturated colours of the image, most frequent first. |
| `add_points` | Append pixel points to a dataset. |
| `move_point` | Move one point. |
| `remove_point` | Remove one point. |
| `auto_trace` | Auto-trace a dataset from its colour: `line` or `markers`; optional `n`, `sampling` (see Line sampling), `metric` and `tolerance` (see Colour metric). |
| `set_trace_settings` | Store a dataset's colour `metric` and `tolerance` with the Project (one undo step). |
| `add_zone` | Add a trace zone stamp (`rect`, `circle` or `stroke`; `include`, `exclude` or `erase`) to a dataset (one undo step; see Trace zones). |
| `clear_zones` | Remove all trace zone stamps of a dataset (one undo step). |
| `set_metadata` | Set paper, page, source, figure, record_type, x_condition, x_unit, y_unit, note, snap_x. |
| `undo` | Undo the last change. |
| `redo` | Redo the last undone change. |
| `save` | Write `project.json` (refused if it changed on disk). |
| `export` | Write the Export and the Overlay; return the `literarthur digitise` line and notes on missing metadata. |

Positions are pixels of the full source image (x right, y down). A dataset is named by its index
(from 0, as in `project_state`) or its exact name. Every tool but `new_project`, `open_project`
and `list_tabs` takes an optional `project` (a Project folder from `list_tabs`): the Project to
act on instead of the active tab (Live mode) or the current Project (Headless mode).

## Colour metric

`auto_trace` compares each pixel's colour with the dataset's colour by a colour metric, and counts
it as the curve when the distance is within `tolerance`. Two metrics:

| `metric` | Distance | Scale | Default `tolerance` |
|---|---|---|---|
| `delta_e` (the default) | CIELAB delta E (CIE76: Euclidean distance in L\*a\*b\*, sRGB read under D65) | 0 for the same colour; 2 to 3 barely visible; about 10 a clearly lighter or darker shade of the same hue; above 50 another colour | 10 |
| `rgb` | Euclidean distance in RGB | 0 to about 441 | 60 |

The effective metric and tolerance of a call are, in this order:

1. `metric` and `tolerance` passed to `auto_trace`.
2. Else the ones stored on the dataset (`set_trace_settings`; the window's auto-trace uses them too).
3. Else `delta_e` with tolerance 10.

A `tolerance` is read in the metric that ends up in use. A `metric` that differs from the
dataset's, passed without a `tolerance`, brings its own default tolerance: the stored one was
counted in another unit. Likewise `set_trace_settings` resets the tolerance to the new metric's
default when it changes the metric (unless a `tolerance` is given); with the same metric and no
`tolerance`, the stored one is kept. At least one of the two must be given. Settings are saved in
`project.json` per dataset (fields `metric` and `tolerance`, left out when unset); the Export is
unchanged.

**Break from earlier versions.** The default metric is now `delta_e`, in headless mode too, and a
dataset saved without a metric reads as `delta_e`. A `tolerance` that an agent wrote for the old
RGB distance (the default was 60) is now a delta E: pass `"metric": "rgb"` with it to keep the old
meaning. No Project stored a tolerance before, so no Project needs migrating. Error messages name
the metric and its default.

## Line sampling

A `line` trace without `snap_x` metadata puts `n` points (default 20) on the curve. `sampling`
chooses how they are spread:

| `sampling` | Points | Notes |
|---|---|---|
| `along_curve` (default) | Evenly spaced along the traced curve (equal arc length in image pixels) | A steep stretch gets as many points as a flat one; the first and last points are the curve's ends. |
| `even_x` | Evenly spaced in data x (log x on a log axis) | The spacing `auto_trace` used before. |

With `snap_x` set, the line is sampled at those x values and `sampling` is ignored; so is it for
`markers`.

**Break from earlier versions.** A line trace now spreads its points along the curve by default,
not evenly in x. Pass `"sampling": "even_x"` to get the old spacing. The window has the same choice
(the Line sampling list beside N in the Trace control, and its default in Settings, stored as
`trace_sampling` in `settings.json`).

## Trace zones

A dataset can carry trace zones that narrow where `auto_trace` looks for its colour, to keep it off
a legend, a neighbouring curve of the same colour or a label. A zone is a stamp: a shape and a
mode. Coordinates are pixels of the full source image, like everything else.

| `add_zone` argument | Meaning |
|---|---|
| `dataset` | Index or exact name. |
| `mode` | `include`, `exclude` or `erase`. |
| `shape` | `rect` (`x`, `y` top-left corner, `width`, `height`), `circle` (`cx`, `cy`, `radius`) or `stroke` (`points`: `[{"px", "py"}, ...]`, at least one, and `radius`: a brush along the polyline, a single point is a disc). Give only the fields of the shape; sizes and radii must be greater than 0. |

Stamps apply **in the order they were added**: where two overlap, the later one wins, so an
`exclude` added after an `include` carves a hole in it, and an `include` added over an `exclude`
lifts it. `erase` clears what earlier stamps did there (neither included nor excluded). A pixel is
covered when its centre is inside the shape, edges included.

The rule `auto_trace` follows, per dataset, over the Crop region (else the whole image):

1. No pixel included: the whole Crop region is searched.
2. Any pixel included: only the included pixels are searched.
3. An excluded pixel is never searched, whatever included it before.

So a dataset with only `exclude` stamps loses those areas, one with an `include` is limited to it,
and erasing every include stamp goes back to rule 1. An `include` that lies wholly outside the Crop
region counts for nothing: the Crop region is searched. When a dataset has zones, the result
message of `auto_trace` says so; if nothing is found, check the zones with `view`.

`view` takes `zones_of` (a dataset index or exact name) to tint that dataset's zones over the image:
`include` translucent green, `exclude` translucent red, nothing for erased or untouched pixels. Only
the dataset asked for is drawn; the zones of the other datasets are neither drawn nor used.
`project_state` gives each dataset's `zone_stamps` count (left out at 0). `clear_zones` removes all
the stamps of a dataset. `add_zone` and `clear_zones` are one undo step each.

Zones are saved in `project.json` per dataset (field `zones`, an ordered list of
`{"mode", "shape": {"kind", ...}}`, left out when there are none); a Project saved without them
loads with none. The Export is unchanged.

## Agent workflow

1. `new_project` or `open_project` (Live mode: `list_tabs` first shows what the user has open;
   pass `project` to work on one of those tabs).
2. `view` the whole image; `set_crop` to the figure if the image holds more (a page).
3. `detect_axes`.
4. `view` zoomed on each axis and read the tick labels. Values come only from the labels.
5. `set_calibration` on tick pixels from `detect_axes`, with the values read (log10 for a log axis).
6. `image_colours`, then `add_dataset` per curve with a colour from that list.
7. `auto_trace` (line or markers) or `add_points`; fix with `move_point` and `remove_point`.
   If other curves are picked up or a faint one is missed, lower or raise `tolerance` (delta E),
   or set the dataset's `metric` and `tolerance` with `set_trace_settings`. To keep a trace off a
   legend or another curve of the same colour, `add_zone` first (`include` the plot area of the
   curve, `exclude` the legend) and check with `view` and `zones_of`.
8. `view` again and `project_state` to check the points against the figure.
9. `set_metadata`.
10. `export`.

## LiterArthur rules

- digiplot never runs `literarthur`. The agent runs the returned `literarthur digitise ...` line
  itself.
- A human compares the Overlay with the figure on the PDF page before LiterArthur's `verified` is
  set. The agent never sets it.
