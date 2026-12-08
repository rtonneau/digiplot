# Ticket 02: line-sampling-core

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] A `LineSampling` type (`EvenAlongCurve`, the default; `EvenInX`) is part of the core trace API (`auto_trace` / `auto_trace_with_zones`) and the `auto_trace` Operation in `ops.rs` (JSON field `sampling`: `along_curve` | `even_x`, optional, default `along_curve`).
- [ ] `EvenAlongCurve` places N Points at equal arc length, in image pixels, along the traced samples. The first and last Points are the curve's ends. Arc length runs across bridged gaps but never across a gap too wide to bridge.
- [ ] `EvenInX` reproduces today's sampling exactly, log-even on a log x axis. Snap-x values override both.
- [ ] Tests: equal on-screen spacing on a curve with a steep stretch for `EvenAlongCurve`. Existing even-in-x tests pass with `EvenInX` selected. The Operation parses with and without `sampling`.

**Files to Touch:**
- `crates/digiplot-core/src/trace.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/lib.rs`
- callers of `auto_trace` in `crates/digiplot/src/main.rs` and `crates/digiplot-mcp/src` (compile only; pass the default)

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All tests pass; clippy and fmt report nothing.

**Notes:**

`TraceResult.x_range` and the GUI's status text describe the N-point read. Keep them meaningful for both modes. Keep LiterArthur-facing behaviour in `digiplot-core` (AGENTS.md).
