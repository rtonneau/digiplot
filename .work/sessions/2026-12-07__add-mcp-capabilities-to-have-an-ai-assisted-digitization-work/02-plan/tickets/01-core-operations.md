# Ticket 01: core-operations

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.55)
**Effort:** high

**Acceptance Criteria:**
- [ ] `digiplot-core` has an `ops` module: a serde `Operation` enum (set crop, set/clear Calibration point, set Calibration (four pixels + values + scales), set rotation correction, add/rename/recolour/remove Dataset, add points, move/remove Point, set metadata field(s)) and `apply(&mut History, Operation) -> Result<OpOutcome, OpError>` making each Operation exactly one undo step; refused Operations leave the History unchanged.
- [ ] A serde `ProjectState` summary (name, image size, crop, Calibration with completeness, Datasets with colour and Points as pixel + value, metadata, can_undo/can_redo) built from a Project.
- [ ] Two-writer guard: opening a Project records a stamp of `project.json` (modified time + length or content hash); a checked save refuses with a typed error when the file changed on disk since; the existing unchecked `save` stays for the GUI until ticket 6.
- [ ] Unit tests cover every Operation, one-undo-step semantics, refusal leaving state unchanged, and the guard.

**Files to Touch:**
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core && cargo clippy --all-targets -- -D warnings
```

Expected:
All tests pass (including new `ops` tests), clippy reports no warnings.

**Notes:**

Use `History::edit` per Operation. Metadata fields: reuse the parsing rules the GUI uses in `crates/digiplot/src/state.rs` (`set_field`, `parse_snap_x`) by moving what is LiterArthur-facing into core if needed, keeping the GUI calling the moved code. Operations stay in pixel space for positions; values are data values. `io.rs` contains a non-ASCII byte that makes grep treat it as binary: use `grep -a`.
