# Ticket 07: gui-trace-and-tick-snap

**Model:** medium
**Model (Jev):** sonnet-5.5 (confidence 0.44)
**Effort:** medium

**Acceptance Criteria:**
- [ ] The Dataset panel has a Trace control: kind (Line / Markers) and N; it runs Auto-trace on the active Dataset with its colour, confirms before replacing a non-empty Dataset, and reports a refusal (no Calibration, nothing matched) in the status line.
- [ ] In a Calibration run, a click within ~8 screen px of a detected tick places the point on the tick; holding Alt places it where clicked; axis detection is cached per image/Crop region.
- [ ] `state.rs` unit tests cover the snap decision (inside/outside radius, Alt).

**Files to Touch:**
- `crates/digiplot/ui/*.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot && cargo clippy --all-targets -- -D warnings
```

Expected:
All digiplot tests pass; no clippy warnings.

**Notes:**

Find the actual `.slint` file location before editing. Trace goes through the same `Operation::AutoTrace` as the agent tool.
