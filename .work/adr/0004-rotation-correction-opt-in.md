# Rotation correction is opt-in per Project

_ADR 0004, recorded 2026-12-07 (session 2026-12-07__zoom-calibration-colors)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

A Project can turn on Rotation correction, which maps pixels to values with all four Calibration points: each pixel is split along the X1→X2 and Y1→Y2 directions, so a rotated or slightly skewed scan still reads right. It is off by default and off for every existing Project, so the same Calibration keeps giving the same Export values (`literarthur check` matches to 1e-6), and the Export's `noRotation` reflects the setting.
