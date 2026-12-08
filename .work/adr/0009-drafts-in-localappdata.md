# New Projects start as autosaved Drafts in LOCALAPPDATA

_ADR 0009, recorded 2026-12-08 (session 2026-12-08__ui-overhaul-multi-figure-projects)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

A new Project (opened image, paste, drop) is created as a Draft in `%LOCALAPPDATA%\digiplot\drafts\<name>.digiplot` and written on every change, instead of asking where to create its folder first: starting work needs no decision, and a crash loses nothing. The first Save asks for a name and location (starting in the default Project folder setting), moves and renames the folder there, and from then on Save writes in place with no autosave; closing a Draft asks Save, Keep draft or Discard. Drafts live outside the user's folders, so a forgotten one costs disk space in LOCALAPPDATA rather than clutter in their papers.
