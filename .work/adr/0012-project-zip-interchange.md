# Project zip as the web and desktop interchange file

_ADR 0012, recorded 2026-12-09 (session 2026-12-09__web-human-wasm-build)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

A browser cannot keep a Project folder, so the Web app saves and opens a Project file: a `.digiplot.zip` holding exactly the Project folder's contents. The desktop app also opens and saves it, so work moves both ways, while the folder stays the desktop's working format. The zip is not a new Project format: unzipped, it is a valid Project folder.
