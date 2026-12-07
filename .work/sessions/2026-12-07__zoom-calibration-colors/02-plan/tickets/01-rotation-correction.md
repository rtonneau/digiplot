# Ticket 01: rotation-correction

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `Calibration` has `rotation_correction: bool`, `#[serde(default)]`; an older `project.json` loads with it false.
- [ ] `set_rotation_correction(bool)` validates like the scale setters. A change that would make a complete Calibration unusable is refused and leaves the Calibration unchanged.
- [ ] With it on, `to_value` decomposes (p − X1) and (p − Y1) in the basis u = X2−X1, v = Y2−Y1, interpolates on linear or log10, and `to_pixel` is its inverse. Parallel axes (zero determinant) are refused with a new `CalibrationError` variant that has a clear message.
- [ ] With it on, `set_point` refuses an X or Y pair at the same 2D pixel. With it off, the checks are the same as today.
- [ ] Tests: a synthetic plot rotated by 3° maps its Calibration points and 5 known points back to their values within 1e-9 on linear and log axes; `to_pixel(to_value(p)) == p`; an unrotated Calibration gives identical values on and off; the existing Export tests are unchanged.
- [ ] The Export writes `"noRotation": false` when the setting is on and `true` when it is off.
- [ ] The UI has a "Correct rotation" checkbox in the Calibration panel. It is undoable, and a refused change shows its message in the status line.
- [ ] The Calibration module doc comment is updated (it no longer says only "no rotation or skew").

**Files to Touch:**
- `crates/digiplot-core/src/calibration.rs`
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All tests pass, including the new rotation tests in `calibration.rs` and the `noRotation` test in `export.rs`. No clippy warnings.

**Notes:**

Keep the off path as the existing per-axis code. Add the oblique path as a separate branch inside `axes()`, or as a second mapping type, so existing values are bit-identical.
