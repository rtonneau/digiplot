# Ticket 09: web-autotrace-zones

**Status:** ✅ Done

## Local Test Result

Verification Step, with `bash scripts/build-wasm.sh` in place of wasm-pack (parent note); full output in
`.scratch/tests/2026-12-09__web-human-wasm-build/evidence/ticket09-verify.txt`:

```
cargo test --release -p digiplot-core autotrace_timing -- --ignored --nocapture && bash scripts/build-wasm.sh && cd web && npm run build && npm test && npx playwright test
```

Result: exit 0.
- Native: `autotrace_timing: 4000x3000, 100 Points, decode + trace ~1.2-1.6 s (decode ~35-55 ms), median of 5` (varies per run; the stored baseline of the last run is 1533.2 ms in `web/e2e/fixtures/autotrace-baseline.json`).
- `npm run build` (tsc + vite build, worker as an ES module) and `npm test` (vitest) pass.
- Playwright: 41 passed, 4 skipped (the perf spec in Firefox and WebKit by design, and the clipboard-paste spec in Firefox and WebKit as before), in all three engines.
- Perf spec (Chromium): browser median 3208.4 ms vs native 1533.2 ms, ratio 2.09x, within the 3x bar (limit 4599.6 ms). That run was under full parallel load (several Playwright workers at once); a solo run of the spec earlier gave 2202.8 ms vs 1588.4 ms, ratio 1.39x. First worker run (starts the worker, compiles its WASM) 2743 ms. Both times and the ratio are in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/autotrace-timing.md`.
- Also: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (whole workspace) pass.

## Review Notes

No review rounds yet (implementer pass only). Checked against the Acceptance Criteria:
- Panel (`web/src/autotrace.ts`): kind, line sampling, N, follow-hidden, metric and tolerance (stored on the Dataset through the binding), Image colour swatches of the shown region (`imageColours`, `colourFromImage`); desktop defaults (Line, N 20, Along curve, follow on, delta E, tolerance 10) asserted in `e2e/autotrace.spec.ts`.
- Zones (`web/src/zones.ts`, `canvas.ts`): Include/Exclude/Eraser, brush with radius, rectangle and circle, Clear zones, green/red overlay (cached bitmap keyed by a new `zoneKey` of the binding), brush ring. Brush strokes were already one undo step in core; the rectangle and circle go through a new binding call `addZoneShape` which uses core's `add_zone_stamp` (one undo step each). Asserted: one undo step per zone, Clear zones one step.
- Worker: `web/src/worker.ts` (own WASM instance), entry point `runTraceJob(image, job)` in the binding. Behaviour is in core: new `crates/digiplot-core/src/trace_job.rs` (`TraceJob`, `TraceOutput`, `run_trace_job_bytes`) and `apply_traced_points` in `ops.rs`; `Operation::AutoTrace` now builds the same `TraceJob`, so both paths trace alike (existing core tests unchanged and green). The main thread builds the job (`Editor.traceJob`), posts the image bytes (transferred) and the job JSON, then applies the answer with `Editor.applyTrace` as one undoable edit. The page is `inert` while the worker runs, so the Points are for the state the worker was given. A Dataset that has Points asks `window.confirm` before replacing (as the desktop does).
- Timing: `crates/digiplot-core/tests/autotrace_timing.rs` generates `tests/fixtures/large-plot.png` (326 KB, deterministic; not in .gitignore, so the parent decides whether to commit it) and writes the baseline JSON and the native part of the evidence; `web/e2e/autotrace-perf.spec.ts` writes the browser part and fails above 3x.
- E2E (`web/e2e/autotrace.spec.ts`): include rectangle + exclude brush, trace, all Points inside the include zone and out of the exclude one, undo removes all Points in one step (zones stay), redo; each zone one step; circle/eraser/Clear zones; replace confirmation; refused trace (no Calibration) reported and the page stays usable.
- Beyond the listed files (all small): `web/src/datasets.ts` (Dataset type gains zones/metric/tolerance fields), `web/src/main.ts`, `web/src/wasm.ts`, `web/src/style.css`, `web/vite.config.ts` (`worker.format = "es"`), `web/e2e/node-shims.d.ts` (writeFileSync, mkdirSync), `crates/digiplot-core/src/{lib,ops,trace}.rs` (exports; `CoveringCurve` derives serde), `crates/digiplot-wasm/Cargo.toml` and `Cargo.lock` (`serde_json`), binding additions `traceJob`, `applyTrace`, `addZoneShape`, `zoneKey`, `reportError`, `runTraceJob`.
- Unit test in core: `trace_job::tests` (a job through JSON and PNG bytes gives the same Points as the in-place trace; refusals are readable). Not covered by `crates/digiplot-wasm/tests-node` (no new Node test of the new binding calls; the e2e exercises them).

## Blockers / Challenges

- The format-1 fixture's own Dataset colour is outside the tolerance of the drawn curve (the ticket 06 note): the e2e picks the reddest Image colour from the panel, which is also what a user does.
- A Python edit wrote a stray cp1252 byte into `web/src/main.ts` ("Tracing…"); `vite build` caught it ("stream did not contain valid UTF-8"); fixed and every edited file checked as valid UTF-8.
- Global `Window.__digiplot` declarations in the new specs conflicted with `open-image.spec.ts`; the new specs use `(window as any).__digiplot` as `calibrate-and-pick.spec.ts` does.
- Timing noise: the browser/native ratio moved between 1.39x and 2.09x across runs (parallel load, native median 1.2-1.6 s). Both are within 3x, but 3x leaves less headroom on a loaded machine.

## Commits

- 8bd9e8f feat(web): Auto-trace in a Web Worker, Trace zones, Image colours; stale-result guard in core (ticket 09)

## Time Spent

34m (ticket-start.js to ticket-complete.js)
