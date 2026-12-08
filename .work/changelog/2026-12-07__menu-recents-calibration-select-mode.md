---
bump: minor
floor: minor
---
- A menu bar with File (Open image…, Open Project…, Open Recent, Save, Settings…, Quit), Edit (Undo, Redo) and Help (About). Open, Save and About move from the toolbar to the menu.
- Open Recent lists the last ten projects opened or created, newest first. A project that no longer opens is removed from the list.
- A Settings dialog sets the default loupe magnification and "Always show", a default project folder (Open image… then creates the project there without asking), and the marker size (S, M or L) on the canvas and in the loupe. It can also clear the recent list. Settings and the recent list are kept in `%LOCALAPPDATA%\digiplot\settings.json`.
- Calibration is now four clicks in a row (X1, X2, Y1, Y2; Esc takes the last one back), then the four values and one Apply, which is a single undo step. Recalibrate places all four again with the old values filled in. To fix one point, drag its cross; to change only the values, edit them and Apply. The X1/X2/Y1/Y2 slot buttons are gone.
- Navigate mode now selects: a click on a point or a calibration cross selects it (Delete removes a point, the arrow keys nudge it), and a click on empty canvas deselects. Navigate never adds anything.
