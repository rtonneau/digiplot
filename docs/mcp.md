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
- `open_project` and `new_project` are refused while the window has unsaved changes.
- The user may edit at the same time, so read `project_state` again before relying on indices.

```text
digiplot --control 7994 [<folder>.digiplot]
digiplot-mcp --connect 7994
```

The port is optional in both commands (default 7994). `--project` is for Headless mode only.

The Control port listens on 127.0.0.1 only, with no authentication, and serves one client at a
time. A client must open with `hello`; a first request of another kind, or a line that is not a
request, gets an error reply and the connection is closed.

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
| `project_state` | The current Project: Crop region, Calibration, datasets and points, metadata, undo/redo. |
| `view` | The Agent view: a PNG of a region with a labelled pixel grid, Calibration points and points drawn. |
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
| `auto_trace` | Auto-trace a dataset from its colour: `line` or `markers`. |
| `set_metadata` | Set paper, page, source, figure, record_type, x_condition, x_unit, y_unit, note, snap_x. |
| `undo` | Undo the last change. |
| `redo` | Redo the last undone change. |
| `save` | Write `project.json` (refused if it changed on disk). |
| `export` | Write the Export and the Overlay; return the `literarthur digitise` line and notes on missing metadata. |

Positions are pixels of the full source image (x right, y down). A dataset is named by its index
(from 0, as in `project_state`) or its exact name.

## Agent workflow

1. `new_project` or `open_project`.
2. `view` the whole image; `set_crop` to the figure if the image holds more (a page).
3. `detect_axes`.
4. `view` zoomed on each axis and read the tick labels. Values come only from the labels.
5. `set_calibration` on tick pixels from `detect_axes`, with the values read (log10 for a log axis).
6. `image_colours`, then `add_dataset` per curve with a colour from that list.
7. `auto_trace` (line or markers) or `add_points`; fix with `move_point` and `remove_point`.
8. `view` again and `project_state` to check the points against the figure.
9. `set_metadata`.
10. `export`.

## LiterArthur rules

- digiplot never runs `literarthur`. The agent runs the returned `literarthur digitise ...` line
  itself.
- A human compares the Overlay with the figure on the PDF page before LiterArthur's `verified` is
  set. The agent never sets it.
