# Ticket 03: colour-metric-gui

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] Next to Trace: a metric choice (ΔE / RGB) and a tolerance slider whose range follows the metric; values are stored on the active Dataset as one undoable step and used by Trace.
- [ ] Settings ▸ Auto-trace sets defaults for new Datasets: metric, tolerance, kind (Line/Markers) and N; new Datasets take them.
- [ ] Switching metric resets the slider to that metric's default.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/control.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass; state/settings tests cover new-Dataset defaults and the per-Dataset value reaching Auto-trace.

**Notes:**

Uses the Operation from ticket 2 so GUI and Live mode share one path.
