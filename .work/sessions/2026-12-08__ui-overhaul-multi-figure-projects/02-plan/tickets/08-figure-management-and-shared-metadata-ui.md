# Ticket 08: figure-management-and-shared-metadata-ui

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] The Project panel has buttons for Add Figure from image… and Add Figure from clipboard, Rename Figure, and Remove Figure (asks for confirmation; disabled for the last Figure). Each calls ticket 3's operations, and a new Figure is selected.
- [ ] A new **Project** menu in the menu bar has: Add Figure from image…, Add Figure from clipboard, and Export all…
- [ ] The Project panel shows the Shared metadata fields. Changing one sets it, and offers (in a confirm dialog) to apply the new value to the Figures still holding the old value.
- [ ] Undo/redo of a step that changed another Figure switches to that Figure first.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/state.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
fmt and clippy are silent. Every `test result:` line reads `ok`, including tabs/state tests:
- undo switching the active Figure;
- the apply-offer listing only the Figures holding the old value;
- remove disabled for the last Figure.

The reviewer also runs the app: add two Figures, rename, remove, undo, edit Paper.

**Notes:**

Add the Figure images with core io (ticket 3). The confirm dialog follows the style of the existing dialogs.
