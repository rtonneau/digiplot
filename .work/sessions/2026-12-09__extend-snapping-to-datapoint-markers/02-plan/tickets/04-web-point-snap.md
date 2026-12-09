# Ticket 04: web-point-snap

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] The wasm binding resolves AddPoint and MovePoint through the editor snap and reports `snapPreview` in Pick mode too, with a kind distinguishing Marker symbol and curve; the in-drag Point position is snapped.
- [ ] `web/src/canvas.ts` draws the Pick preview distinctly per kind (no web Loupe preview: out of scope); the Snap tooltip mentions Points; the web help shows the updated core `SHORTCUT_HELP` (change `shortcuts.ts` only if text is duplicated there).
- [ ] Tests: a wasm node test (`crates/digiplot-wasm/tests-node/`) on a synthetic image built in the test (PNG bytes generated in JS, or a new small fixture file) with one red Marker symbol and an active Dataset coloured red: a Pick click near it lands on its centre, and with Alt does not; Vitest stays green. A Playwright check is optional and not part of the Verification Step.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass; `npm test` passes in `web/`.

**Files to Touch:**
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-wasm/tests-node/`
- `web/src/canvas.ts`
- `web/src/wasm.ts`
- `web/src/main.ts`
- `web/src/shortcuts.ts` (only if help text is duplicated there)

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && bash scripts/build-wasm.sh && node --test crates/digiplot-wasm/tests-node/ && (cd web && npm test)
```

Expected:
All commands succeed; node and Vitest suites pass.

**Notes:**

Existing: `snapped_calibration` (~524), `snap_preview` scene field (~287), `Action::AddPoint`/`MovePoint` (~595), `moving_point` (~2283) in lib.rs; `scene.snapPreview` drawn in canvas.ts ~304, typed in wasm.ts ~43. Playwright runs against the dev server (`window.__digiplot` hook); skip the e2e addition if browsers are not installed and say so.
