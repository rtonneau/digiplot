# Colour metric and tolerance are per Dataset, CIELAB ΔE by default

_ADR 0007, recorded 2026-12-08 (session 2026-12-08__gui-workflow-improvements)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Auto-trace compares colours by a Colour metric, RGB distance (0 to about 441, default 60) or CIELAB ΔE (default 10), and each Dataset stores its metric with its tolerance, so a Project traces the same on any machine. Settings ▸ Auto-trace only sets the default for new Datasets, and switching a Dataset's metric resets its tolerance to that metric's default. The default is ΔE, also in headless mode and for a Dataset saved without a metric, so an agent's `tolerance` now means ΔE unless it passes `metric: "rgb"`. That is a documented break in the MCP tools, not a migration: no Project stored a tolerance before.
