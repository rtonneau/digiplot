---
bump: minor
floor: minor
---
- New `digiplot-mcp` MCP server: an AI agent can create or open a Project, view the image with a labelled pixel grid, detect axes and ticks, calibrate, add Datasets, trace or pick Points, set metadata, undo/redo and export (Export, Overlay and the `literarthur digitise` line). See `docs/mcp.md`.
- Live mode: start the window with `digiplot --control [<port>]` (default 7994) and `digiplot-mcp --connect [<port>]` drives it; each agent change is one undoable step in the window.
- Auto-trace in the Datasets panel: fill the active Dataset from its colour, along a line (at the snap-x values, else N points) or at marker centroids.
- In a Calibration run, a click snaps to the nearest detected tick; hold Alt to place it exactly where clicked.
- Save now asks before overwriting a `project.json` that another program changed on disk.
