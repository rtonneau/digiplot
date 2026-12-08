# Ticket 01: best-path-curve-search

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `follow()` + `choose()` for Line traces are replaced by a best-path search over column runs. Edges go from a run to a run in a later column within `JUMP_BASE` + `JUMP_PER_GAP` per skipped column and within the bridge limit. Dynamic programming picks the path covering the most columns, and the smoothest on ties (least total change of run centre).
- [ ] A new synthetic test reproduces the report: a curve with a plateau and a steep falloff, open circles of the same colour sitting on the line (including one at the peak). The Line trace reaches the end of the falloff, and no read Point lies on a circle's arc away from the line.
- [ ] The `ignored` count still reports noticeable matching structures left out of the chosen path (e.g. a legend sample).
- [ ] All existing tests in `trace.rs` pass. The module docs describe the new method.

**Files to Touch:**
- `crates/digiplot-core/src/trace.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core trace && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All trace tests pass, including the new falloff-through-markers test; clippy and fmt report nothing.

**Notes:**

Diagnosis (in the grill resume): at the peak, greedy nearest-run matching moved the main piece onto a circle's top arc (1 px nearer). The arc ended, and the line was 5 px away, past `JUMP_BASE`, so the piece died. `choose()` then dropped the falloff pieces: they were too short in columns (under 20 % of the longest piece) or overlapped the main piece. Model the test image on the real one: a line about 2 px wide, open circles of radius about 4 px with a 1 px outline, the same RGB as the line, and a falloff of about 7 px per column. Keep "one point per column" reading (run centre). Prefer columns covered over arc length as the score: arc length favours detours round markers.
