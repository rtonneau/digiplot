---
bump: minor
floor: minor
---
- Open several Projects at once as tabs; `+` opens a Start page, tabs that don't fit are listed under ▾, and the open tabs come back after a restart.
- Paste an image with Ctrl+V, or drop PNG/JPEG files and `.digiplot` folders on the window, to create or open Projects.
- Paint Trace zones per Dataset (green include, red exclude, eraser) to steer Auto-trace toward or away from parts of the image.
- Auto-trace compares colours by CIELAB ΔE by default, so close shades of a curve's colour are found; each Dataset has its own metric (ΔE or RGB) and tolerance slider, with defaults in Settings ▸ Auto-trace.
- The Metadata panel is hidden behind View ▸ Metadata, and the Loupe controls moved to a toolbar under the menu bar.
- MCP: agents can list the window's tabs and act on a named Project, add or clear Trace zones, and pass `metric` to `auto_trace`. Breaking: `tolerance` now means ΔE unless `metric` is `rgb`; run `digiplot-mcp` and the window from the same build.
