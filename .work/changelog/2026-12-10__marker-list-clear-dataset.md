---
bump: minor
floor: minor
---
- Clear points: empty a Dataset's Points at once, after a confirmation; Undo brings them back (desktop and web; MCP `clear_points`).
- Snap's Markers option now snaps onto thin open circles whose anti-aliased outline has small gaps, and Auto-trace Markers finds them too.
- Marker list: Detect lists the Marker symbols of the active Dataset's colour in a new Markers view (Points | Markers toggle); remove false ones, add them as Points, select one to pan to it. The list is saved with the Dataset, and Snap uses it when present.
- Marker mode: draw a box around a Marker symbol that Detect missed to add it to the Marker list.
- MCP tools `detect_markers`, `list_markers`, `add_marker`, `remove_marker` and `markers_to_points`.
