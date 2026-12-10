# Ticket 07: web-marker-list

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `digiplot-wasm` exposes the Marker list Operations, the list read, and `Mode::Marker`.
- [ ] The web app has the same Points | Markers toggle, the Markers view (Detect, Add as Points, Remove, select to pan), a Marker mode button with a box drag and click-to-select, and listed markers drawn on the canvas.
- [ ] Every list change goes through the binding's undo.
- [ ] Vitest covers the Markers view rendering and actions. The Playwright spec `web/e2e/markers.spec.ts` covers Detect on a fixture image with open rings, boxing a marker, clicking a listed marker to select it, and Pick snapping onto a listed marker.
- [ ] `node --test` tests of the wasm package cover the new bindings.

**Files to Touch:**
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-wasm/tests-node/`
- `web/src/points-table.ts`
- `web/src/datasets.ts`
- `web/src/canvas.ts`
- `web/src/main.ts`
- `web/src/style.css`
- `web/src/markers.ts` (new, if the view outgrows points-table.ts)
- `web/src/markers.test.ts` (new)
- `web/e2e/markers.spec.ts` (new)
- `web/e2e/fixtures/`

**Verification Step:**

Run:
```bash
cargo clippy --all-targets -- -D warnings && cargo fmt --check && bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/ && cd web && npm test && npm run build && npx playwright test
```

Expected:
The wasm package builds, and all node, Vitest and Playwright tests pass in Chromium, Firefox and WebKit. Clippy and fmt report nothing.

**Notes:**

Detect runs synchronously, as ticket 3 measured. Follow how the canvas draws Points and Zone strokes.
