---
bump: minor
floor: minor
---
- Optional rotation correction for the calibration ("Correct rotation" in the Calibration panel): reads slightly rotated or skewed scans correctly. It is off by default, so existing projects export the same values.
- Each dataset keeps its own colour. You can pick it from presets, type it as `#rrggbb`, choose one of the colours found in the image, or take it with an eyedropper. The colour appears on the canvas and in the overlay, and the export writes it as WebPlotDigitizer's `colorRGB`.
- A new dataset starts with a curve colour taken from the image when one is available.
- A floating loupe magnifies the area around the cursor while calibrating and picking (off, 2×, 4× or 8×; "Always show" turns it on in every mode).
- The arrow keys move the selected point or calibration point by one screen pixel, or ten with Shift, and Ctrl+Z undoes a whole run of moves at once.
