# Ticket 03: settings-dialog

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] File → Settings… opens a Settings dialog with: default Loupe magnification (off/2×/4×/8×), Always show by default, default Project folder (path text, Choose… and Clear buttons), marker size S/M/L, a Clear recent list button, and Close.
- [ ] Every change is saved to `settings.json` at once. Changing the Loupe defaults also applies them now. The side panel still changes only the current values.
- [ ] When a default Project folder is set and exists, Open image… creates the Project there without the second folder dialog. When the folder is gone, it falls back to the dialog with a status message.
- [ ] Marker size scales the Point markers and Calibration crosses (and their tags) on the canvas and in the Loupe. M is today's size. The Overlay PNG is unchanged (core untouched).
- [ ] Clear recent list empties Open Recent.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass. A unit test maps S/M/L to the marker scale factor, and the Overlay tests in core are unchanged.

**Notes:**

If `HIT_RADIUS` is tied to the marker size, scale it with the factor so large markers stay clickable over their whole area. Pick S/M/L as about 0.7×, 1×, 1.5×.
