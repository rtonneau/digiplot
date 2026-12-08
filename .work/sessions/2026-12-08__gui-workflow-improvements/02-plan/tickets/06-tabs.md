# Ticket 06: tabs

**Model:** heavy
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] Per-Project state (History, folder, dirty mark, view, pending calibration…) lives in a per-tab struct; the window holds a list of tabs and an active index.
- [ ] A tab strip with `+`; `+` opens a Start page (drop zone placeholder, Open image…, Paste button placeholder wired in ticket 8, Open Project…, Recent Projects).
- [ ] Open image/Open Project from a Start page fill that tab; elsewhere they open a new tab; opening an already-open Project switches to its tab.
- [ ] Tabs shrink to a minimum width; beyond that a ▾ button lists every tab.
- [ ] Closing a dirty tab asks first; quitting asks about each unsaved Project.
- [ ] Open tabs' folders and the active tab are saved in Settings and restored at start, read fresh from disk; missing folders are skipped with a notice.
- [ ] Live mode keeps working against the active tab.

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot/src/view.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass; tests cover tab open/switch/close, dirty prompts' decision logic, duplicate-open switching, and settings restore with a missing folder.

**Notes:**

Largest refactor. First extract per-tab state with one tab and identical behaviour, then add the strip. Keep the existing save-time changed-by-another-program check per tab.
