# Ticket 06: wasm-binding

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] New workspace member `crates/digiplot-wasm` (cdylib plus rlib, wasm-bindgen) depends on `digiplot-core` with `default-features = false` and has no behaviour of its own. It also compiles natively, so workspace clippy and tests cover it
- [ ] It exposes an editor handle with: Tabs created from image bytes (name and time passed in) or Project file bytes, close and switch; pointer press, move and release and key events in screen pixels; mode and tool setters; Calibration values and Apply; Datasets and Points; metadata fields; undo/redo; Figure add, rename, remove and switch; Trace zones and Auto-trace (synchronous); Image colours; scene data for drawing (View, crosses, Points, Datasets, zone mask, Loupe sample) as plain objects or typed arrays; Figure exports as named byte buffers; and Project file bytes for Save
- [ ] `wasm-pack build crates/digiplot-wasm --target web --release --out-dir ../../web/pkg` produces `digiplot_wasm.js`, `.d.ts` and `_bg.wasm`
- [ ] A Node test (`crates/digiplot-wasm/tests-node/`) loads the package with `initSync` from the `.wasm` bytes, opens each golden fixture as a Project file, sends a scripted calibration and point sequence on a fresh image, reads back the scene, and checks the fixture exports byte for byte against the goldens
- [ ] AGENTS.md's Layout lists `crates/digiplot-wasm`

**Files to Touch:**
- `Cargo.toml`
- `crates/digiplot-wasm/Cargo.toml`
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-wasm/tests-node/package.json`
- `crates/digiplot-wasm/tests-node/binding.test.mjs`
- `AGENTS.md`
- `.gitignore`

**Verification Step:**

Run:
```bash
wasm-pack build crates/digiplot-wasm --target web --release --out-dir ../../web/pkg && node --test crates/digiplot-wasm/tests-node/ && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
web/pkg contains the three files; node --test reports all tests passing; cargo checks exit 0

**Notes:**

`web/pkg/` is a build output: gitignore it. Time values come from JS `Date.now()`.
