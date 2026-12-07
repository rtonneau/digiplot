# Export values rounded to 6 significant digits, always floats

_ADR 0003, recorded 2026-12-07 (session 2026-12-07__standalone-mvp)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Exported values are rounded to 6 significant digits and always written as JSON floats (`10.0`, never `10`), not as full f64. `literarthur check` matches records against the file (1e-6 relative), so re-exporting the same project must give the same text, and LiterArthur turns JSON integers into integer records, so a value that happens to round to an integer would otherwise change type.
