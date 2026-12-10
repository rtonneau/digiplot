# Ticket 03: marker-list-model-ops

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `Dataset` gets an optional Marker list: detected markers, boxed markers and removed positions, each a pixel position. Serialized only when present. Old Projects load unchanged, and a Project with a list round-trips through `project.json` and the Project file zip.
- [ ] `detect_markers { dataset }` (one undo step) rebuilds the detected markers with the shared detector, within the Auto-trace search area (Crop region, plot frame, Trace zones). It keeps boxed markers, and it skips any detection whose centre is within a symbol size of a removed position. Like `auto_trace`, it needs the image (`apply_with_image`).
- [ ] `add_marker { dataset, x, y, width, height }` (box, one undo step) adds a boxed marker at the centroid of the Dataset-colour pixels in the box with holes filled, or at the box centre if none match. If a listed marker lies inside the box, the outcome names that marker as selected, nothing is added, and no undo step is added.
- [ ] `remove_marker { dataset, index }` (one undo step) removes a listed marker; removing a detected one records its position as removed.
- [ ] `markers_to_points { dataset, indices? }` (one undo step) adds Points at the selected (or all) listed markers, skipping any marker that already has a Point within 2 px.
- [ ] `ProjectState` (the read side) exposes each Dataset's Marker list.
- [ ] Tests for each of the above, including a re-Detect that keeps a boxed marker and a removal.
- [ ] Detect timing is measured in release mode on an image of about 900×700 with about 20 rings (a `#[ignore]` test or bench that prints it), and the number is recorded in the ticket's commit log. If it is over 300 ms, stop and report before ticket 4.

**Files to Touch:**
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-core/src/point_snap.rs` (or `markers.rs` from ticket 1)
- `crates/digiplot-core/src/trace.rs` (reuse of the search area only)
- `crates/digiplot-core/src/project_file.rs` (round-trip test only, if needed)

**Verification Step:**

Run:
```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
```

Expected:
All workspace tests pass, including `literarthur_import`, unchanged (the Export is not affected). Clippy and fmt report nothing.

**Notes:**

ADR 0013 and the glossary entry **Marker list** define the behaviour. The selected marker is UI state, not Project state. Name the serialized field `markers`, choose clear sub-field names, and document them in the struct docs. Add each Operation's JSON shape to the ops.rs module doc example list. Any other crate that constructs `Dataset` with a struct literal needs the new field (use `..Default::default()` or the existing constructor); the workspace-level verification catches that.
