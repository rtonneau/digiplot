# Ticket 04: marker-snap-and-mode

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `editor::snap_point` / `snap_dataset_point`: with Markers on and a Marker list present, the Markers step snaps to the nearest listed marker within the radius (`PointSnapKind::MarkerSymbol`). Without a list, it detects live as before. Lines and Grid are unchanged. Tests cover snapping onto a boxed marker, ignoring a removed one, and the live fallback.
- [ ] The editor has a `Mode::Marker`. Dragging produces an action that adds a marker by box, and a click on a listed marker produces an action that selects it. Both are unit-tested like the other modes.
- [ ] `crates/digiplot/src/main.rs` (`state_mode()`, `mode_hint`) and `crates/digiplot-wasm/src/lib.rs` (the mode-name function and the mode hints) handle `Mode::Marker`, so the workspace builds. The hint text describes box-drag-to-add and click-to-select.
- [ ] The Markers Snap-option help text, in the desktop hint near the Snap options and in the web hint strings, says that a Dataset's Marker list is used when it has one.

**Files to Touch:**
- `crates/digiplot-core/src/editor/mod.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot-wasm/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo build --workspace && cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
The workspace builds and every test passes, including the new snap-on-list and Marker mode tests. Clippy and fmt report nothing.

**Notes:**

No Marker mode button yet: tickets 6 and 7 add the UI. This ticket only keeps the other crates compiling and their hint text right.
