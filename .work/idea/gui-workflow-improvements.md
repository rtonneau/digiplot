---
status: promoted
scope: project
created: 2026-12-08
reviews: 0
promoted_to: digiplot:2026-12-08__gui-workflow-improvements
---

## Problem

Using digiplot on a paper with several figures is slow, and Auto-trace is hard to control:

- One window holds one Project, so moving between figures means closing one and opening another.
- An image can only come in through File ▸ Open image… There is no clipboard paste and no drag and drop.
- Auto-trace searches the whole Crop region. The user can't steer it toward one part of the image or away from another, so curves of a similar colour, legends and labels get in.
- Colour matching is strict: Euclidean RGB distance at a fixed tolerance of 60, which the GUI can't change. Close shades of the same curve colour are missed.
- The Metadata panel takes side-panel space even though it is filled once per figure.
- The Loupe settings take side-panel space too.

## Decisions

### Tabs
- A **tab** is one open Project. Save, undo/redo and the dirty mark belong to each tab.
- A `+` button opens an empty tab that shows a **Start page**: a drop zone, Open image…, Paste (Ctrl+V), Open Project… and the Recent Projects list.
- Open image, Paste and Drop on the Start page fill that tab. Anywhere else they open a new tab.
- Closing a tab with unsaved changes asks first. Quitting asks about each unsaved Project.
- On restart, the tabs open at quit come back, with the same tab active. Their Project folders and the active tab are kept in Settings. A missing folder is skipped with a notice.

### Import
- **Paste** (Ctrl+V) creates `pasted-<timestamp>.digiplot/` in the default Project folder, with the image saved as PNG. If no default folder is set, the user is asked for one, as Open image does today.
- **Drop**: each PNG or JPEG dropped becomes a Project. A dropped `.digiplot` folder (or its `project.json`) opens that Project. If that Project is already open in a tab, the drop switches to that tab and does not open a second copy.

### Live mode
- Operations sent through the Control port name the Project they act on (it is not always the active tab). Agents can list the open tabs and work on a tab in the background. This extends the Control protocol and the `digiplot-mcp` tools.

### Trace zones
- Each Dataset has **Trace zones** that the user paints with a round brush of adjustable size. Include zones show as transparent green, exclude zones as transparent red. An eraser brush removes either colour. Painting one colour over the other replaces it.
- Auto-trace rule:
  - With no include zone, the whole Crop region is searched.
  - With any include zone, only the include zones are searched.
  - Exclude zones are always removed from the search, even where they overlap an include zone.
- Only the active Dataset's zones are drawn and used.
- Zones are part of the Project. They are saved in its folder, painting them can be undone, and they come back when the Project is reopened.
- Auto-trace uses zones in the GUI, headless and live modes. An agent can set or clear them as an Operation. The Export does not change, so LiterArthur's importer is not affected.

### Colour matching
- Auto-trace compares colours by a perceptual distance (CIELAB ΔE) instead of RGB distance, so lighter and darker shades of the same hue match and other hues don't.
- A tolerance slider sits next to Trace, and each Dataset remembers its own value.
- A new **Settings ▸ Auto-trace** section holds the defaults for new Datasets: tolerance, kind (Line or Markers) and N. Headless agents have no user Settings, so they use the core defaults unless they pass their own values.

### Layout
- The Metadata panel is hidden by default. A **View ▸ Metadata** toggle shows or hides it, and the choice is saved in Settings.
- A new thin **toolbar** goes under the menu bar, above the tab strip. It holds compact Loupe controls: an Off/2×/4×/8× segmented control and an "always on" toggle. The Loupe controls leave the side panel. The toolbar leaves room for other view controls later.

## Open questions

- Is there a limit on the number of open tabs, and what happens when the tabs don't fit: the strip scrolls, or a menu lists them?

## Plan

1. **Layout**: the Metadata panel is hidden by default behind View ▸ Metadata, and the choice is remembered. A toolbar under the menu bar holds compact Loupe controls (Off/2×/4×/8×, always on), and the side panel loses its Loupe group.
2. **Perceptual colour match**: Auto-trace matches colours by CIELAB ΔE, so a curve drawn in close shades traces fully. Each Dataset has a tolerance slider saved in the Project. Settings ▸ Auto-trace sets the default tolerance, kind and N. The MCP docs and tests describe `tolerance` as ΔE.
3. **Trace zones in the core**: each Dataset's include and exclude zones are stored in the Project. Auto-trace follows the include/exclude rule in headless, live and GUI modes. An agent can set or clear zones as an undoable Operation. Projects saved without zones still load.
4. **Trace zone painting**: a brush and an eraser of adjustable size. The active Dataset's zones show as transparent green and red. Painting is undoable and Trace uses the result.
5. **Tabs**: several Projects in one window. A `+` button opens a Start page. Each tab has its own undo and dirty mark. Closing a tab or quitting asks about each unsaved Project. The last open tabs come back after a restart.
6. **Live mode addressed by Project**: agents list the open tabs and send Operations to a named Project, including a tab in the background. The Control protocol, the MCP tools, `docs/mcp.md` and the stdio tests are updated.
7. **Paste and drop**: Ctrl+V creates a `pasted-<timestamp>` Project. Dropped PNG/JPEG files and `.digiplot` folders open in new tabs, or fill an empty Start page. A Project already open switches to its tab. This milestone starts by checking that Slint's file drops and clipboard images work on Windows.

## Risks

- **One Project per window**: the GUI assumes it throughout (`main.rs`, `state.rs`, the Live control in `control.rs`). Moving to many Projects per window is the largest refactor of this Idea.
- **Addressed Operations**: naming the Project in each Operation changes the Control protocol and the MCP tools, so `docs/mcp.md` and the stdio tests (`mcp_stdio.rs`) must change with it.
- **Trace zone storage**: zones are a new kind of data in the Project folder. A pixel mask per Dataset can be large, so the format matters (a PNG per Dataset, or run-length encoding in `project.json`). A Project saved without zones must still load.
- **ΔE changes the tolerance scale**: an agent's `tolerance` (RGB distance, 0 to about 441, default 60) gets a new meaning (ΔE, about 0 to 100). That needs either a migration or a clearly documented break. Error messages and tests that mention "tolerance 60" change too.
- **Slint support**: Slint 1.19.1 (the version in use) has a `DataTransfer` type that carries images and file paths, and a drag-and-drop item. It is not yet confirmed that Windows file drops and clipboard images reach the app through the winit backend. If they don't, milestone 7 needs a platform crate.
- **Restored tabs vs the file-changed check**: a Project reopened at start may also be open in another window or edited by an agent. That collides with the existing check for a `project.json` changed by another program.

## Changelog

- 2026-12-08 — grill
- 2026-12-08 — plan
- 2026-12-08 — promote
