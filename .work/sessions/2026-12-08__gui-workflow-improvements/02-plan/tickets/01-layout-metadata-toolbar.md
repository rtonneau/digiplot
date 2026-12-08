# Ticket 01: layout-metadata-toolbar

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] The Metadata panel is hidden by default; View ▸ Metadata toggles it and the choice persists in Settings.
- [ ] A thin toolbar under the menu bar holds an Off/2×/4×/8× segmented Loupe control and an "always on" toggle, wired to the existing Loupe state.
- [ ] The side panel no longer has the Loupe group.
- [ ] Settings without the new field load with Metadata hidden.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/settings.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass; a settings test covers the default and round trip of the Metadata toggle.

**Notes:**

Keep the toolbar generic enough for future view controls. Loupe behaviour itself does not change.
