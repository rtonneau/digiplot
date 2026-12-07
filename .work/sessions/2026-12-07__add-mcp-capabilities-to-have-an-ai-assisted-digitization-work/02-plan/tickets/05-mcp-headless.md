# Ticket 05: mcp-headless

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.55)
**Effort:** high

**Acceptance Criteria:**
- [ ] New workspace crate `crates/digiplot-mcp` with binary `digiplot-mcp` (rmcp =3.12.1 `server`,`macros`,`transport-io`; tokio; base64; png via `image`) serving MCP over stdio.
- [ ] Tools: `open_project`, `new_project` (image path + parent folder), `project_state`, `view` (returns image content + region/scale text), `set_crop`, `detect_axes`, `set_calibration`, `set_rotation_correction`, `add_dataset`, `rename_dataset`, `recolour_dataset`, `remove_dataset`, `image_colours`, `add_points`, `move_point`, `remove_point`, `auto_trace`, `set_metadata`, `undo`, `redo`, `save`, `export` (writes Export + Overlay, returns paths and the `literarthur digitise …` line).
- [ ] Headless executor: holds the open Project(s) with a History; every change is saved at once through the checked save; a guard refusal names Live mode as the fix.
- [ ] The tool layer talks to an executor trait so ticket 6 can add a remote one.
- [ ] An integration test spawns the binary, initialises MCP, lists tools, and runs new_project → set_calibration → add_dataset → auto_trace → export on a synthetic image, checking the Export file.

**Files to Touch:**
- `Cargo.toml`
- `crates/digiplot-mcp/Cargo.toml`
- `crates/digiplot-mcp/src/main.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-mcp && cargo clippy --all-targets -- -D warnings
```

Expected:
The stdio integration test passes; no clippy warnings.

**Notes:**

Follow `C:\DEV\RUST\egui-rad-builder\src\mcp\mod.rs` and `tests\mcp_stdio.rs` for rmcp usage. Tool descriptions should teach the workflow (view → detect_axes → set_calibration from tick labels → trace or pick → export → a human checks the Overlay). Never call `literarthur`.
