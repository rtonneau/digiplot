# A project is a folder holding a copy of its image

_ADR 0002, recorded 2026-12-07 (session 2026-12-07__standalone-mvp)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

A digiplot Project is a folder `<name>.digiplot/` holding `project.json`, a copy of the source image and the exports, not a file that points at the image. `literarthur page --png` writes its image to the OS temp folder, which may be cleaned, and a self-contained folder keeps the calibration evidence with the work.
