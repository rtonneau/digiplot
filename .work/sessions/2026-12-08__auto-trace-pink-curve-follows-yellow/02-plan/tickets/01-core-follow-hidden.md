# Ticket 01: core-follow-hidden

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `auto_trace_with_zones` (or a new sibling taking the same plus covering colours) accepts the covering curves as `(name, colour, metric, tolerance)`. An empty list gives today's output exactly.
- [ ] The Grid marks covering pixels (matching a covering colour and not the target), within the same search area and the target's Trace zones.
- [ ] The best-path search scores a target column above a covering column. It never returns a path without a target run. The "ignored" count still counts only target structures.
- [ ] `TraceResult` records the columns read along each covering Dataset, and `describe()` reports them (e.g. "hidden under Sim over 120 columns").
- [ ] `Operation::AutoTrace` has `follow_hidden: Option<bool>` (serde default: absent means true), passes the other Datasets of the Figure as covering curves when true, and passes none when false.
- [ ] Synthetic regression test: a pink curve whose rise and tail are covered by a yellow stroke drawn on top, which separates from pink in the middle. The pink trace spans the full curve, and its Points in the separated middle lie on pink (within 1.5 px).
- [ ] Tests: follow-hidden off gives today's result on that image. A figure with only the covering colour gives NothingMatched. All existing tests pass.

**Files to Touch:**
- `crates/digiplot-core/src/trace.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core
```

Expected:
No fmt diff, no clippy warnings, all digiplot-core tests pass, including the new hidden-stretch tests.

**Notes:**

The module doc of trace.rs describes the path search. Add a paragraph on hidden stretches. Diagnosis on the real Draft: pink is hidden over image x 104–217 px (the rise) and x 460–480 px (the tail), and the crossing at x 332–350 is already bridged. The Draft is at `%LOCALAPPDATA%\digiplot\drafts\pasted-20261208-213220.digiplot`. A temporary check against it is welcome, but the committed test must be synthetic. Other callers of `Operation::AutoTrace` (GUI main.rs, MCP tools.rs, tests) must compile: pass `None` (or the existing default) for now, and ticket 2 wires the setting.
