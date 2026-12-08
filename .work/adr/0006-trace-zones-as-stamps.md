# Trace zones are stored as ordered stamps in project.json

_ADR 0006, recorded 2026-12-08 (session 2026-12-08__gui-workflow-improvements)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Each Dataset's Trace zones are an ordered list of stamps inside its entry in `project.json`: brush strokes (centre points and a radius), rectangles or circles, each one include, exclude or erase, rasterised in order at Auto-trace time, so a later stamp replaces an earlier one where they overlap. A pixel mask (a PNG per Dataset, or run-length encoding) was rejected: stamps stay small, move with the Dataset when it is renamed or deleted, fit the existing whole-Project undo snapshots, and give the GUI brush and an agent's rectangles and circles one format. A Project saved without zones loads with none.
