# Ticket 03: colour-metric-gui

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: fmt exit 0, clippy exit 0, tests exit 0 (all suites ok, 0 failed). Output kept in `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/03-verification.txt`. Not run: the window itself (no GUI session), so the Slint layout is compiled but not seen.

## Review Notes

Base commit: 8f806640af2c415e0ed92953bb83f1dac161a350.

- AC1: Trace panel has a metric ComboBox (ΔE/RGB) and a tolerance slider (max 100 for ΔE, 442 for RGB) with its value. Metric change and slider release call `Operation::SetTraceSettings` through `apply` (one undo step each); Trace's `AutoTrace` leaves metric/tolerance `None`, so it reads the active Dataset's values. Test `a_new_dataset_takes_the_settings_defaults_and_traces_with_them` (state.rs) covers the Operation, undo, and the stored tolerance reaching Auto-trace.
- AC2: `Settings` gains `trace_metric`, `trace_tolerance`, `trace_kind`, `trace_n` (old settings files read as defaults). Settings dialog has an "Auto-trace defaults" section. `add_dataset` stores metric and tolerance on the new Dataset in the same edit as the add (one undo step) and sets the Trace control's kind and N to the defaults. Kind and N are not Dataset fields, so they only seed the control. Tests in settings.rs cover defaults, round trip and bad tolerance.
- AC3: a metric switch goes through `SetTraceSettings` with no tolerance, which core resets to the metric's default (core-tested in ticket 02); the Settings default metric does the same via `Settings::set_trace_metric`.
- `control.rs` needed no change.

## Blockers / Challenges

None beyond compile and clippy fixes (callback and property name clash in Slint, clippy field_reassign_with_default in tests).

## Commits

- 2a88b27 feat: per-Dataset metric and tolerance controls, Auto-trace defaults in Settings (ticket 03)

## Time Spent

6m (ticket-start.js to ticket-complete.js)
