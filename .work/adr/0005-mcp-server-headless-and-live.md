# digiplot-mcp: a separate binary, headless or attached to the GUI over a local control port

_ADR 0005, recorded 2026-12-07 (session 2026-12-07__add-mcp-capabilities-to-have-an-ai-assisted-digitization-work)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

AI agents reach digiplot through `digiplot-mcp`, a separate stdio MCP binary (rmcp + tokio), not a subcommand of the GUI (whose release build has no console) nor a feature of `digiplot-core` (which LiterArthur may link). It runs headless on Project folders, or with `--connect <port>` forwards the same Operations as JSON lines to a GUI started with `digiplot --control <port>` (127.0.0.1 only, default 7994), which applies each one as an undoable History step. The Operation vocabulary and the image helpers (Auto-trace, Axis detection) live in `digiplot-core`, so both executors and the GUI share one behaviour; this follows the ArtCraft apps' live/headless convention on this machine.
