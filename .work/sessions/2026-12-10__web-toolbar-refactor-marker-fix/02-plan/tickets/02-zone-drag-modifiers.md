# Ticket 02: zone-drag-modifiers

**Model:** medium
**Effort:** high

**Acceptance Criteria:**
- [ ] In Zone mode, a plain drag paints with the brush chosen in the Trace zone panel (Include by default), Ctrl (or Cmd) + drag paints Exclude, and Shift + drag paints Erase, for that drag only; the panel's chosen brush does not change.
- [ ] The override works for the brush stroke and for the rectangle and circle shapes, on web and desktop.
- [ ] `SHORTCUT_HELP` lists "Ctrl + drag (Zone)": exclude and "Shift + drag (Zone)": erase, and the web Help panel and desktop Shortcuts dialog show them.
- [ ] The Trace zone panel shows the hint line "Drag: chosen brush · Ctrl: exclude · Shift: erase".
- [ ] When Ctrl and Shift are both held, Shift (erase) wins; the core test covers it.
- [ ] The canvas keeps suppressing the browser context menu (already done in `canvas.ts` for every mode), so a Ctrl+click in Zone mode opens none.
- [ ] A desktop App test (`cargo test -p digiplot`, modelled on the existing App tests in `main.rs`) feeds a Ctrl and a Shift drag-start through the callback path and asserts the brush of the stamp added.

**Files to Touch:**
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`
- `web/src/canvas.ts`
- `web/src/zones.ts`
- `web/e2e/autotrace.spec.ts`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core zone && cargo test -p digiplot && bash scripts/build-wasm.sh && cd web && npm test && npx playwright test autotrace
```

Expected:
New core tests show that `press` in Zone mode with the Ctrl modifier gives an Exclude paint drag, with Shift an Erase drag, and with both an Erase drag. The new desktop App test passes. All Rust, Vitest and Playwright tests pass, including a Playwright Ctrl+drag that adds an exclude stamp.

**Notes:**

`Drag::press(scene, pan, button, at)` builds `Drag::Paint { brush: scene.brush, … }`. Add a modifier argument, or a `brush_override: Option<Brush>`, and keep the other modes unaffected. The web `CanvasView.pointerDown` passes `e.ctrlKey || e.metaKey` and `e.shiftKey` to `editor.pointerDown`, and the shape path (`shapeDrag` → `addZoneShape`) needs the same override, captured at pointer-down. On the desktop, the Slint `drag-start` callback must carry the modifiers (check `ImageCanvas`'s pointer event). If both Ctrl and Shift are held, Shift (erase) wins: state it in the help.
