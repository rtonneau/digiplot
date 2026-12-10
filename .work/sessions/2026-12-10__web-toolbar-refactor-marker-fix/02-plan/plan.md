# Implementation Plan

**Session:** web-toolbar-refactor-marker-fix
**Date:** 2026-12-10T13:47:01.299Z
**Estimated effort:** 2 days

## Strategy

Core behaviour first, then the UIs on top of it. The marker-box fix and the zone drag modifiers are core changes, each with a thin web and desktop hook. Next, the Figure side panel, a core `SidePanel` change that both UIs mirror, moves Crop, Clear crop and Fit off the toolbar. With the toolbar slimmed, the shared SVG icons and the new web Toolbar (Snap split button included) land, then the desktop copy of that layout. The web build date is independent and comes last.

## Tickets Overview

- **Ticket 1:** In Marker mode, a box with no pixel of the Dataset colour adds no marker: core error, status message on web and desktop, MCP test.
- **Ticket 2:** Zone drag modifiers. Ctrl+drag excludes and Shift+drag erases, for brush, rectangle and circle, on web and desktop, listed in the shortcut help.
- **Ticket 3:** A new Figure side item (core `SidePanel::Figure`, web and desktop) holding Crop, Clear crop and Fit; entering Crop mode opens it; Open Project file… moves from the web toolbar to the web Project panel.
- **Ticket 4:** Shared SVG icons and the new web Toolbar: Undo, Redo | Calibrate | Navigate, Pick, Marker, Zone | Snap magnet + ▾ popover | Save; e2e specs follow.
- **Ticket 5:** The desktop gets the same layout: icon Toolbar below the tabs, Snap split button with popup, Loupe options row moved below the Toolbar, menu bar kept.
- **Ticket 6:** Web build date in the About dialog and a footer line on the Start page.

## Sequencing Rationale

Tickets 1 and 2 change core behaviour that the UIs call, and they are independent of the layout. Ticket 3 changes core's `SidePanel` indices, which both UIs depend on, and it takes Crop, Clear crop and Fit off the toolbar before the Toolbar is rebuilt. Ticket 4 creates the shared icons that ticket 5 reuses on the desktop. Ticket 6 touches only the web build and can go anywhere; it is last because it is the smallest.

## Risks & Mitigation

- **Risk:** Adding `SidePanel::Figure` shifts the side-panel indices, which breaks desktop bindings and web mirrors that hard-code 0–4. → **Mitigation:** derive the indices from core (`index`/`from_index`), update the Slint `side-panel == N` checks together, and keep the existing side-bar tests (Rust and Vitest) green.
- **Risk:** Playwright specs click moved testids (`mode-crop`, `open-project`, `snap`, the toolbar `save`). → **Mitigation:** keep the testids on the moved elements, add a helper in `web/e2e/side.ts` to open the Figure panel, and run all three browsers.
- **Risk:** Slint SVG rendering, and its popup for the Snap ▾, may differ from the browser. → **Mitigation:** simple stroke-only SVGs with `currentColor`-free fills (Slint `colorize`), and a check by running the desktop app.
- **Risk:** Ctrl+drag on macOS opens the context menu in some browsers. → **Mitigation:** treat metaKey as Ctrl; the canvas already suppresses `contextmenu`, keep it so.

## Assumptions

- `bash scripts/build-wasm.sh` must run before `npm test` / Playwright whenever the binding changes.
- A box with any Dataset-colour pixel (at the Dataset tolerance) still adds a marker. Only a box with none is refused.
- The keyboard shortcuts do not change. The desktop menu bar stays as it is.
