# Ticket 06: side-toolbar-and-panels

**Model:** medium
**Model (Jev):** sonnet-5.5 (confidence 0.14)
**Effort:** high

**Acceptance Criteria:**
- [ ] A vertical toolbar on the right edge has the items Project, Calibration, Datasets, Metadata and Export. One panel shows at a time, and Calibration shows at startup.
- [ ] Clicking the active item collapses the panel (the canvas widens); clicking any other item opens its panel. A pure function in `state.rs` decides this and is unit-tested.
- [ ] The panels hold what they held before, and behave as before:
  - Calibration: today's Calibration section;
  - Datasets: the dataset list, point list, Auto-trace and zones;
  - Metadata: the metadata fields.
- [ ] The Export panel has:
  - Export JSON;
  - Export CSV, with a Long/WPD layout choice saved in Settings;
  - Export Overlay;
  - Export all… (opens a folder dialog; the status line lists what was written and what was skipped).
- [ ] The View ▸ Metadata toggle and its saved setting are removed, and an old settings file still loads.
- [ ] The Project item shows a placeholder panel (ticket 7 fills it). The selected item is kept per window, not per tab.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/settings.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot
```

Expected:
fmt and clippy are silent. `test result: ok`, including:
- the `side_panel_*` state tests (open, switch, collapse on re-click);
- a settings test: an old file with the metadata toggle still loads, and the CSV layout round-trips.

The reviewer also runs the app on a v1 Project: switch every panel, calibrate, add a dataset, trace, export.

**Notes:**

Move panel contents and keep their existing callbacks and properties; this is layout, not behaviour. Unicode or simple glyphs are fine for the toolbar icons, with a tooltip naming each item.
