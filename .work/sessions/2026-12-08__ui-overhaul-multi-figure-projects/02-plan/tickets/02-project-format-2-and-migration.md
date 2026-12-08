# Ticket 02: project-format-2-and-migration

**Model:** heavy
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] Format 2 on disk:
  - `project.json` holds `format_version: 2`, the name, the Shared metadata and the Figure list (slug, order).
  - Each Figure has `figures/<slug>/figure.json` plus its image copy and its Exports.
- [ ] A format-1 folder opens as a one-Figure Project, and opening it never writes.
- [ ] Migration happens at the next Save:
  - the new files are written first;
  - the image and existing exports move into `figures/<slug>/`;
  - the old `project.json` is kept as `project.v1.json`.
- [ ] A failure mid-migration leaves a folder that still opens (as v1 or as v2).
- [ ] A v2 Project with two Figures saves and reopens equal.
- [ ] The two-writer guard (`ProjectStamp` / changed-on-disk) detects an outside change to `project.json` or to any `figure.json`.
- [ ] The WPD Export of a migrated v1 Project is byte-identical to its v1 Export.
- [ ] docs/literarthur-interface.md notes the Figure folders, and that the per-Figure Export is unchanged.

**Files to Touch:**
- `crates/digiplot-core/src/io.rs`
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/export.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `docs/literarthur-interface.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot-core io && cargo test
```

Expected:
fmt and clippy are silent. Every `test result:` line reads `ok`, including new `io` tests:
- v1 open without a write;
- v1→v2 migration with `project.v1.json`;
- mid-migration failure that still reopens;
- v2 round trip with two Figures;
- changed-on-disk detection for a `figure.json`;
- byte-identical Export after migration.

**Notes:**

ADR 0008 records this decision. Export writes now go to the Figure folder (`figures/<slug>/`). Headless MCP saves after each change, so a v1 folder opened headless is migrated at its first change; that is expected, and the test should cover it.
