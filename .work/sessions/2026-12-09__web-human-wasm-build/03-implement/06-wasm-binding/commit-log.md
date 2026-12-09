# Ticket 06: wasm-binding

**Status:** ✅ Done

## Local Test Result

Command (the Verification Step with `wasm-pack build ...` replaced by `scripts/build-wasm.sh`, per the parent's scope note; extra clippy run added), full output in `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/06-verification.log`:

```
bash scripts/build-wasm.sh && ls web/pkg && node --test crates/digiplot-wasm/tests-node/   && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test   && cargo clippy -p digiplot-core --no-default-features --all-targets -- -D warnings
```

Result: exit 0. `web/pkg` holds `digiplot_wasm.js`, `digiplot_wasm.d.ts`, `digiplot_wasm_bg.wasm` (and `digiplot_wasm_bg.wasm.d.ts`). `node --test`: 20 tests, 20 pass, 0 fail. cargo fmt, workspace clippy and the core `--no-default-features` clippy clean; `cargo test` all ok (core 504, digiplot 107, others pass; digiplot-wasm has no native tests, only its Node test).

Correction pass 1: added `Editor.pointerCancel()` (drops the drag, applies nothing) with a Node test (press, move, cancel: Point unmoved, next press and undo work); the Trace zones test now asserts `autoTrace(...) === true` after giving the Dataset the fixture's image colour (`colourFromImage(0)`; its stored colour was outside tolerance of the curve) and pins the Point count 3 -> 20; per-fixture `exportFigure` test asserts `got.size > 0`. Re-ran the full command above: exit 0, `node --test` 21/21 pass, fmt, workspace clippy, cargo test and core no-default-features clippy clean. Log: `.scratch/tests/2026-12-09__web-human-wasm-build/evidence/06-verification-pass1.log`.

## Review Notes

- Workspace member `crates/digiplot-wasm` (cdylib + rlib), `digiplot-core` with `default-features = false` (workspace dependency), `wasm-bindgen = "=0.2.130"`, plus `serde` and `serde-wasm-bindgen` (already in the local registry cache) to return plain objects. It compiles natively (clippy/test cover it) and for wasm32.
- `Editor` handle in `src/lib.rs` wraps `editor::{Drag, Action, Scene, Calibrate, Selection, View}`, `Session` + `MemoryStorage`, `ops::*`, the in-memory Project/Export API: tabs (image bytes + name + `Date.now()` ms, Project file bytes, close, switch), pointer press/move/release and key events in screen pixels, mode/brush/snap/loupe setters, Calibration state and Apply, Datasets/Points, metadata (Figure and Shared, with the apply offer), undo/redo, Figure add/rename/remove/switch, Trace zones and synchronous Auto-trace, Image colours, scene data (view, crosses, points, crop and crop drag, snap preview; zone overlay and loupe sample as typed arrays), Exports as `NamedBytes` lists, `saveProjectFile()` bytes. Behaviour follows `crates/digiplot/src/main.rs`; no logic of its own beyond wiring (names of modes and strings).
- Build: `scripts/build-wasm.sh` (cargo build wasm32 release, then `wasm-bindgen --target web --out-dir web/pkg`); wasm-pack not used, as decided in the scope note. `web/pkg/` gitignored; `AGENTS.md` Layout lists the crate and script.
- Node test (`tests-node/binding.test.mjs`, `package.json` with `"main"` so `node --test crates/digiplot-wasm/tests-node/` works as a directory argument under Node 25): zips each golden fixture folder (stored entries) as a Project file, opens it with `initSync`, checks `exportAll` and each Figure's `exportFigure` byte for byte against the goldens, and a Save/reopen round trip; a scripted calibration (4 clicks, values, refusal with 3 of 4), picking, drag, delete, undo/redo, nudge, metadata, colour and Export on a generated fresh PNG; view/wheel, pasted name, Figure add/switch/rename/remove/undo, last Figure refusal, zone overlay, Auto-trace, brush stroke, metric, loupe, Shared metadata, modes.
- Changed after first run: fixtures loop skipped the non-directory `.gitattributes`; expectations used `0.0` style value text; `figure` getter renamed `figureJson` (name clash with the private helper).

## Blockers / Challenges

- `wasm-pack` is not installed: used wasm-bindgen-cli 0.2.130 directly (parent decision). The ticket's literal `wasm-pack build` line is therefore not what was run.
- `node --test <dir>` treats the directory as a module under Node 25 (`Cannot find module`); fixed by giving `tests-node/package.json` a `main` pointing at the test file.
- The Rust side has no native unit tests: `JsError`/`JsValue` cannot run off wasm32, so coverage is the Node test through the built package (as the ticket specifies).
- Remaining gap: the Loupe "sample" is the RGBA patch of image pixels around a point plus the Loupe geometry; the page does the magnified drawing. No Rust-side snap/zone parity test beyond the scripted ones.

## Commits

- 4341cad feat(wasm): digiplot-wasm binding over the core editor, with golden Node tests (ticket 06)

## Time Spent

15m (ticket-start.js to ticket-complete.js)
