---
bump: minor
floor: minor
---
- Line Auto-trace follows a curve through markers of the same colour sitting on it, and through steep stretches, instead of stopping where the line meets a marker (#3).
- Line sampling: a Line trace's N Points are now spread evenly along the curve by default, so steep stretches get as many Points as flat ones; choose "Even in x" beside N or in Settings for the old spacing. MCP: `auto_trace` takes `sampling` (`along_curve`, the default, or `even_x`).
