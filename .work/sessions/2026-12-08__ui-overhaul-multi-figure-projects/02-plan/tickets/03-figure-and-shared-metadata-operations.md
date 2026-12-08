# Ticket 03: figure-and-shared-metadata-operations

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] Core has Project-level operations, each one undoable History step:
  - add a Figure (from an image file or in-memory image: copies it into `figures/<slug>/`, unique slug from the stem);
  - rename a Figure (sets its metadata `figure` name, never the slug);
  - remove a Figure (refused for the last one);
  - set a Shared metadata field;
  - apply a Shared field's new value to the Figures whose value equals the old one.
- [ ] A new Figure copies Paper, Source, Record type, X condition, X unit and Y unit from the Shared metadata; editing a Figure's copy leaves other Figures unchanged.
- [ ] History records, for each step, the Figure it changed (or none, for Project-level steps), and undo/redo report it so the UI can switch to it.
- [ ] Removing a Figure deletes its folder only at Save; undo restores it before then.

**Files to Touch:**
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/metadata.rs`
- `crates/digiplot-core/src/history.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/io.rs`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core && cargo test
```

Expected:
fmt and clippy are silent. Every `test result:` line reads `ok`, including new tests:
- the Shared metadata copy on add;
- an edit to one Figure leaving the others unchanged;
- apply-to-Figures matching only the old value;
- remove-last refused;
- remove → undo before Save keeping the folder;
- History reporting the changed Figure on undo and redo.

**Notes:**

Keep the image copy in io (it is disk work) and the model change in project/ops, so a Figure add is undoable in the model while its image stays on disk until Save decides. Orphaned Figure folders (from removing a Figure, or undoing an add) are cleaned at Save.
