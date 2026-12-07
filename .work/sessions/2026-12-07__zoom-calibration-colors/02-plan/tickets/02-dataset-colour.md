# Ticket 02: dataset-colour

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `Dataset` has `colour: Option<[u8; 3]>`, `#[serde(default)]`. Opening a Project fills a missing colour with `PALETTE[index % 8]`, so every loaded Dataset has a colour.
- [ ] `Project::set_dataset_colour(index, [u8; 3])` is undoable through `History::edit`, and an out-of-range index is refused.
- [ ] `add_dataset` gives the new Dataset a colour (for now, the first palette colour no other Dataset uses, falling back to cycling).
- [ ] Deleting a Dataset leaves the colours of the others unchanged (test).
- [ ] The Overlay markers, lines and legend use the stored colour (tests updated).
- [ ] The Export writes WPD's `colorRGB` for each Dataset in the shape WPD uses, checked against the WPD source or a real WPD export. The LiterArthur import test still passes.
- [ ] `docs/literarthur-interface.md` notes that `colorRGB` is written and ignored by the importer.
- [ ] The canvas markers and the Dataset list in the UI use the stored colour.

**Files to Touch:**
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot-core/src/overlay.rs`
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot-core/src/lib.rs`
- `crates/digiplot-core/tests/literarthur_import.rs`
- `crates/digiplot/src/main.rs`
- `docs/literarthur-interface.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All tests pass, including the new tests for colour persistence, older-Project fill-in, colour after a delete, and Export `colorRGB`.

**Notes:**

`dataset_colour(index)` can remain as the palette lookup. Callers that draw a Dataset should read the stored colour instead.
