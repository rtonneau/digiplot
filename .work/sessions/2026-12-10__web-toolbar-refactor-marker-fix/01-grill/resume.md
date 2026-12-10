# Session: web-toolbar-refactor-marker-fix

**Date:** 2026-12-10T13:32:55.985Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Four connected UI changes and one bug, on the web page and the desktop app:

1. In Marker mode, a box drawn over nothing (white background) still adds a boxed marker.
2. The web toolbar is a row of text buttons mixing figure edits (Crop, Clear crop, Fit), modes, Save and Open Project file. It should become one icon Toolbar, with the figure tools moved to a new "Figure" side item.
3. Zone mode should take the brush from modifiers: drag = the panel's brush (Include by default), Ctrl+drag = exclude, Shift+drag = erase.
4. Snap should be a clickable magnet button with a small ▾ arrow opening a panel with the Snap options (Grid, Lines, Markers).
5. The desktop UI should look the same as the web page.
6. The web page should show its build date.

## Context & Constraints

- **Current behavior:** `add_marker` (`crates/digiplot-core/src/ops.rs`) puts the marker at the box centre when `boxed_centroid` finds no Dataset-colour pixel. The web toolbar (`web/src/main.ts` `renderToolbar`) has Undo, Redo, Navigate, Crop, Calibrate, Pick, Zone, Marker, Clear crop, Fit, Save and Open Project file… as text buttons. A second options row holds the Snap checkbox, Grid, Loupe, Help, Settings…, About and the readout. The Lines/Markers Snap boxes sit in the Datasets panel. The side bar (`web/src/side-bar.ts`, mirroring core's `SidePanel`) has Project, Calibration, Datasets, Metadata and Export. The zone brush (Include/Exclude/Eraser) is chosen only by the Trace zone panel buttons. The desktop (`crates/digiplot/ui/app.slint`) has a menu bar, a View row above the tabs (Loupe + Snap + Grid/Lines/Markers), the tabs, then a mode row of text buttons. Its Project side panel already has "Open Project file…". The web About dialog shows the version only.
- **Pain point:** a white box creates a spurious marker that Snap then snaps onto. The toolbar is long, text-only and mixes concerns. Choosing a zone brush needs a panel round-trip. Snap's options are scattered. Web and desktop differ.
- **Dependencies:** keep every LiterArthur-facing behaviour in `digiplot-core`. The export format does not change. The web side bar mirrors core's `SidePanel` / `STARTUP` / `side_panel_after_click`. Existing e2e specs use the `mode-*`, `snap`, `snap-grid`, `snap-lines`, `snap-markers`, `save` and `open-project` testids. The MCP `add_marker` tool shares the core operation.
- **Tech stack:** Rust 2024 workspace (`digiplot-core`, `digiplot` with Slint ~1.19, `digiplot-wasm`, `digiplot-mcp`). Web: Vite + TypeScript, Vitest (jsdom), Playwright (Chromium, Firefox, WebKit).

## Success Metrics

- In Marker mode, a box with no pixel of the Dataset colour adds no marker. The status line says why, and the core `AddMarker` operation (MCP too) returns an error instead of adding at the box centre. A box around a listed marker, or a click on one, still selects it.
- Web and desktop show the same single Toolbar below the tabs: Undo and Redo (arrow icons), Calibrate (icon + label), Navigate, Pick, Marker and Zone (icon + label), the Snap magnet toggle with a ▾ that opens a panel with Grid / Lines / Markers, and Save (icon). Each button has a tooltip with its name and shortcut. Open Project file… is no longer on the Toolbar.
- A new "Figure" side item, after Project, on web and desktop, holds Crop mode, Clear crop and Fit. Entering Crop mode opens it.
- In Zone mode, a plain drag paints with the brush chosen in the Trace zone panel (Include by default), Ctrl+drag excludes and Shift+drag erases, for that drag only. This works for the brush, rectangle and circle shapes, on web and desktop, and is listed in the shortcut help.
- The Lines/Markers boxes in the Datasets panel stay, in sync with the Snap ▾ panel.
- The web Project panel has an "Open Project file…" button.
- The web About dialog and a small line at the bottom of the Start page show the build date (UTC), set at build time.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm test` and the Playwright suite pass.

## Architecture & Approach

- **Marker fix (core):** `add_marker` returns a new `OpError` (for example `NoColourInBox`) when `boxed_centroid` gives `None`, in place of the box-centre fallback. The Operation doc comment changes to match. The web binding and the desktop show the error in the status line. Core and MCP tests cover the white box.
- **Zone modifiers (core):** the pointer-down of the editor takes the modifier state. In Zone mode Ctrl (or Cmd) picks Exclude and Shift picks Erase for that drag, else the panel's brush. The web shape drags (rectangle and circle in `canvas.ts`) pass the same override to `addZoneShape`. The desktop forwards modifiers from Slint. The shortcut help (`SHORTCUT_HELP`) lists both modifiers.
- **Figure side panel (core + both UIs):** add `SidePanel::Figure` after Project in core. Entering Crop mode opens Figure, the way Calibrate opens Calibration. The web `SIDE_ITEMS` and the desktop `SideItem` list get a Figure item holding Crop, Clear crop and Fit.
- **Icons:** our own simple SVG files in one shared folder (`assets/icons/`: undo, redo, calibrate, navigate, pick, marker, zone, magnet, save, chevron-down). Vite imports them with `?raw` and inlines them; Slint loads them with `@image-url`. No new dependency.
- **Web Toolbar:** `renderToolbar` builds Undo | Redo | Calibrate | Navigate Pick Marker Zone | Snap split button (magnet toggle + ▾ popover with Grid/Lines/Markers) | Save. The options row keeps Loupe, Help, Settings…, About and the readout. The Datasets panel keeps its Lines/Markers boxes, synced through `syncSnapBoxes`. The Project panel gets "Open Project file…".
- **Desktop:** the same layout in `app.slint`. The menu bar stays. The View row moves from above the tabs to below the Toolbar as the options row (Loupe). The Toolbar uses the same icons and the same Snap split button with a popup. The Figure side item holds Crop, Clear crop and Fit.
- **Build date:** `vite.config.ts` `define: { __BUILD_DATE__ }` (ISO UTC at build time). About shows "digiplot <version> · built <date>", and the Start page has a grey footer line.

## Assumptions & Trade-offs

- A box with any pixel of the Dataset colour (at the Dataset tolerance) still counts, so a line through the box still adds a marker. Only a box with none is refused.
- The zone panel buttons stay as the default brush. The modifiers override them for one drag; they do not change the panel's choice.
- Ctrl and Cmd (metaKey) both mean exclude on web.
- Fit moves to the Figure panel with Crop, even though it is a view action. The keyboard shortcuts for Fit and the modes do not change.
- The desktop menu bar (File/Project/Edit/Help) is kept. Only the rows under it change.
- No icon library: own SVGs, so no licence notice is added.
- The Datasets panel's Snap boxes are kept as a second place, by choice.
- Not doing: new shortcuts, a theme change, or a change to the export format.

## Open Questions

None.

## Notes

- The glossary was updated during the grill: Toolbar (new term), Snap (magnet button and ▾ panel), Marker list (a box with no Dataset-colour pixel adds nothing), Trace zone (Ctrl/Shift drag modifiers).
- The user said "Figure entry on right hand side vertical tool bar" and "Open Project File is already on right nav bar". The second is true of the desktop Project panel only, so the web Project panel gets the button.
- Existing Playwright specs that click `mode-crop`, `open-project`, `snap` and similar testids must follow the move. Keep the testids where the element still exists.
