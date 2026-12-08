# Ticket 10: drafts

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.6)
**Effort:** high

**Acceptance Criteria:**
- [ ] Open image, paste and drop create the Project in `%LOCALAPPDATA%\digiplot\drafts\<name>.digiplot` (a taken name gets `-2`, ...), with no folder prompt.
- [ ] A Draft is written after every History step; a saved Project is not autosaved.
- [ ] The first Save of a Draft opens a save dialog (name + location, starting in the default Project folder setting) and moves and renames the folder, falling back to copy + delete across drives. It then updates the tab, the file guard and Recent Projects.
- [ ] Closing a Draft tab, or the window with Draft tabs open, asks Save / Keep draft / Discard. Discard deletes the Draft folder.
- [ ] Recent Projects and the Start page mark Drafts, and reopening one works.

**Files to Touch:**
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/tabs.rs`
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test draft && cargo test
```

Expected:
fmt and clippy are silent. The `draft_*` tests are listed and pass:
- core io: same-volume move, copy fallback, a name clash in the target, a failed move leaving the Draft intact;
- tabs: the close prompt for a Draft and none for a saved Project, Drafts marked in Recent, the autosave trigger after an edit.

Every `test result:` line reads `ok`.

**Notes:**

ADR 0009. A Project is a Draft when its folder is under the drafts directory, so no flag is needed on disk. The drafts directory derives from `settings::config_dir()`. The default Project folder setting stays, as the start directory of the Save dialog. v1 Projects are never Drafts.
