# Ticket 01: core-operations

**Status:** ✅ Done

## Local Test Result

Verification Step: `cargo test -p digiplot-core && cargo clippy --all-targets -- -D warnings`
- `cargo test -p digiplot-core`: 126 passed, 0 failed (1 pre-existing ignored integration test needing the literarthur binary). The new tests are in `ops::tests` and `io::tests` (stamp / checked save), plus the moved hex and metadata tests.
- `cargo clippy --all-targets -- -D warnings`: no warnings.
- Also run: `cargo fmt --check` clean; full workspace `cargo test`: digiplot 63 passed, digiplot-core 126 passed, 0 failed.
- Output kept in `.scratch/tests/2026-12-07__add-mcp-capabilities-to-have-an-ai-assisted-digitization-work/evidence/` (fmt.txt, clippy.txt, verification.txt, cargo-test-workspace.txt).

## Review Notes

Base: 0a13ad5f560ae6ba207ff76c86f03db7fa742baf. Pre-existing changes: none (clean tree). Mode: delegate (implementer opus, effort high).

Checked against the Acceptance Criteria:
- `digiplot-core::ops`: serde `Operation` (`#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]`): set_crop, clear_crop, set_calibration_point, clear_calibration_point, set_calibration (four points + x_scale/y_scale/rotation_correction, each optional = keep current), set_axis_scales, set_rotation_correction, add_dataset, rename_dataset, recolour_dataset, remove_dataset, add_points, move_point, remove_point, set_metadata (map of fields, all or none). `apply(&mut History, Operation) -> Result<OpOutcome, OpError>` goes through `History::edit`: one undo step per Operation, an Operation that changes nothing records no step (`OpOutcome.changed = false`), a refused one leaves the whole History equal to before (tests compare the cloned History, stacks included).
- Datasets are referenced by index or by exact name (`DatasetRef`, untagged); colours as `"#rrggbb"` or `[r,g,b]`; metadata values as text, number, list of numbers or null. `OpError` messages name what is wrong and what exists (for example the dataset list, the point count, the calibration slot, the metadata field).
- `ProjectState` (name, image size, crop, `CalibrationState` with `complete`/`missing`/`problem`, Datasets with hex colour and Points as pixel + value, metadata, can_undo/can_redo), `ProjectState::of(&History)` and `::new(&Project, ..)`; values are null until the Calibration is complete.
- Two-writer guard in `io.rs`: `ProjectStamp` (length + content hash of `project.json`), `ProjectFile` (`open`, `create`, `changed_on_disk`, `save_checked` -> `IoError::ChangedOnDisk`, `save_overwriting` for the "user agreed" path). `Project::save` / `open` / `create` unchanged for the GUI.
- Moved from `crates/digiplot/src/state.rs` into core (LiterArthur-facing text rules, now shared with Operations): `parse_value`, `parse_snap_x`, `format_snap_x`, `MetaField` (+ `UNSET`, `field_text`, `set_field`) in `metadata.rs`, `parse_hex`/`format_hex` in `colours.rs`. `state.rs` re-exports what `main.rs` uses, so the GUI calls the moved code; their tests moved with them, `choice_index` (UI index) stays in `state.rs` with its own test.
- `CalibrationSlot` gained serde (`x1`..`y2`) and `Display`.

Beyond the ticket text (small, needed for a point-by-point agent flow): `set_axis_scales` (a log axis could not otherwise be set when points are placed one by one). `MetaField` serialises as the `Metadata` field name (`record_type`, `snap_x`), distinct from the GUI panel's `key()`.

Remaining gap, for later tickets: positions are not range-checked against the image size (same as the GUI Project API); the stamp check and the write are not one atomic step.

Independent review (opus, fresh context, base 0a13ad5, stable diff): all 5 criteria met; 0 P0-P2, 2 P3.
- P3 ops.rs untagged DatasetRef/ColourSpec/MetaValue give serde's generic "did not match any variant" error: deferred to ticket 05 (the MCP layer wraps parse errors with a hint).
- P3 no-op Operations still say "set"/"cleared": fixed by the parent: `apply` prefixes "no change (already so): " when nothing changed; test `clearing_an_unset_point_is_not_an_undo_step` asserts it.
- Gap: fmt evidence predated the last state.rs edit: parent re-ran `cargo fmt --check` (clean), clippy -D warnings (clean), `cargo test` (digiplot 63, core 126, 0 failed) after the fix.
Acceptance: criteria met, verification re-run by the parent, no unresolved actionable findings.

## Blockers / Challenges

None. (One clippy `unused_imports` on the first re-export list in `state.rs`, fixed by re-exporting only what the GUI uses; one test fixture fix for a log-axis check.)

## Commits

- d081c21 feat(core): Operations, ProjectState and the two-writer guard (ticket 01)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
