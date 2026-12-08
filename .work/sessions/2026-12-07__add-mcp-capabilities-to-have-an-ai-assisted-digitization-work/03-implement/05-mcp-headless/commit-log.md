# Ticket 05: mcp-headless

**Status:** ✅ Done

## Local Test Result

Verification Step: `cargo test -p digiplot-mcp && cargo clippy --all-targets -- -D warnings`: exit 0. digiplot-mcp unit tests 12 passed; stdio integration test `digitises_a_synthetic_plot_over_stdio` 1 passed (1.6 s); clippy clean (evidence/05-verification-step.txt).

Workspace: `cargo fmt --check` exit 0 (evidence/05-fmt-check.txt); `cargo test` exit 0: digiplot 63, digiplot-core 181, literarthur_import 1 (+1 ignored, as before), digiplot-mcp 12 + 1, 0 failed (evidence/05-full-tests.txt). `cargo tree -p digiplot-core -e normal` has no rmcp or tokio.

Agent-facing output checked by hand by piping JSON-RPC into the binary (.scratch/.../05-tools-list.jsonl): tool schemas show the dataset reference and colour as anyOf with agent-facing descriptions; argument-shape errors (missing field, unknown `kind`) come back from rmcp as tool errors (`isError: true`), not protocol errors.

## Review Notes

Base: 9b3b2e45425b30e2cad179174fb42b1c46d9fc3d. Pre-existing changes: a one-line wording fix in ticket 04's commit log (session record, parent-owned). Mode: delegate (implementer opus, effort high).

Changed files: `Cargo.toml` (workspace member), `Cargo.lock` (rmcp 3.12.1, schemars, tokio... added), new `crates/digiplot-mcp/{Cargo.toml, src/main.rs, src/tools.rs, src/headless.rs, tests/mcp_stdio.rs}`. No change to digiplot-core or the GUI.

Against the Acceptance Criteria:
- AC1 crate/binary: `crates/digiplot-mcp`, binary `digiplot-mcp`, rmcp `=3.12.1` (default-features off; `server`, `macros`, `transport-io`), tokio (`rt`, `macros`, `io-std`, current-thread runtime), base64 0.22, PNG via `image` (png feature only). Serves MCP on stdio, following egui-rad-builder's `src/mcp/mod.rs` pattern (`#[tool_router]`, `#[tool_handler]`, `ServerConfig`, `ContentBlock::image`). CLI: `digiplot-mcp [--project <folder>]`, `--help`, `--version`; an unknown argument (e.g. `--connect`, ticket 06) exits 2 with the usage.
- AC2 tools: the 22 listed, exactly (unit test on the router and the stdio test on `tools/list`). `set_crop` also clears (`clear: true`), since `clear_crop` is not in the list. Not exposed as tools (in the Operation vocabulary but not in the ticket list): `set_calibration_point`, `clear_calibration_point`, `set_axis_scales`; `set_calibration` takes the scales. `view` returns an image item (base64 PNG, `image/png`) and a text item with the `AgentViewInfo` JSON. `export` returns `export`, `overlay`, `digitise_command`, `notes` (unset paper -> `<paper>`, metadata literarthur digitise will need, empty datasets left out) and `next` (run the line yourself; a human compares the Overlay with the PDF page before `verified`). Instructions and tool descriptions teach the workflow (view -> detect_axes -> read labels -> set_calibration on tick pixels -> image_colours/add_dataset -> auto_trace or add_points -> view/project_state -> set_metadata -> export -> human check) and say digiplot never runs literarthur; nothing in the crate calls it.
- AC3 headless executor (`headless.rs`): holds every opened Project (keyed by canonical folder) with its History and decoded image; one is current (`open_project`/`new_project` set it; every tool without one says to call them). Every changing Operation, undo and redo is saved at once through `ProjectFile::save_checked`; on refusal the in-memory History is restored, so memory and disk agree, and the message says project.json changed on disk, the Project is probably open in the window, and names Live mode (`digiplot --control 7994` + `digiplot-mcp --connect 7994`) or reopening. `export` and `save` refuse the same way when the file changed on disk (an Export of a state nobody sees would be misleading evidence). `open_project` on an already-open folder keeps its History when project.json is unchanged, else reloads it (note in the result). `new_project` over an existing folder points to `open_project`.
- AC4 executor trait (`tools.rs`): `Executor: Send` with `open_project`, `new_project`, `state`, `apply(Operation)`, `view(ViewRequest)`, `detect_axes(region)`, `image_colours(region)`, `undo`, `redo`, `save`, `export`; results are serde types (`ProjectInfo` = folder + flattened `ProjectState` + note, `Step`, `Saved`, `Exported`) except `View` (PNG bytes + info), so ticket 06 can carry them over JSON lines (or move them to core as its notes say). The tool layer only parses arguments into Operations and formats results; `serve_stdio(Box<dyn Executor>)` and `DigiplotMcp::new` take any executor.
- AC5 stdio integration test: spawns the binary, initialises, checks serverInfo/instructions, lists tools (names, descriptions, object schemas), then new_project -> view -> detect_axes -> set_calibration -> image_colours -> add_dataset -> auto_trace (line, n 12) -> set_metadata -> export on a synthetic 400x300 plot; reads the Export: one dataset `OH`, 12 points, x ascending, every y within 1 data unit of the drawn line; Overlay written; digitise line starts `literarthur digitise Doe_2020` with `--page 7 --type gvalue`. Also: undo/redo reflected in project.json, a hinted error for `dataset: {"name": ...}`, auto_trace refusal without `replace`, the two-writer guard (file rewritten outside -> refused, file untouched, state rolled back), and reopening.

Ticket 01 deferred finding (untagged-enum errors): handled. `dataset` and `colour` arguments are taken as raw JSON (schema from local `DatasetSchema`/`ColourSchema` helper enums) and parsed with a hint naming the expected shape and echoing the value; `set_metadata` names the valid fields for an unknown key and the value shapes for a bad value. Unit tests assert the hint and that "untagged" never shows.

Remaining gaps: `--connect` and the Remote executor are ticket 06 (the refusal message already names them). `view` encodes PNG at default compression; large views are a few hundred kB of base64. Positions are not range-checked against the image (as in core).

Independent review (opus, fresh context, base 9b3b2e4, stable diff): all criteria met; 0 P0-P2, 3 P3. Parent re-ran fmt --check, clippy -D warnings and cargo test (63 + 181 + 1 + 12 + 1, 0 failed).
- P3 INSTRUCTIONS / refusal text name `--control` / `--connect`, which ticket 06 adds: carried into ticket 06's brief (land in the same session).
- P3 INSTRUCTIONS and save/undo/redo/export descriptions are Headless-only wording; the Executor trait has no mode hook: carried into ticket 06's brief (mode-specific or neutral wording).
- P3 `--project` startup path untested beyond argument parsing: accepted as is (not a criterion); noted for ticket 06, which touches main.rs.
Acceptance: criteria met, verification re-run, the two forward-looking findings are owned by ticket 06.

## Blockers / Challenges

None. (First build and test run passed; `cargo fmt` reflowed my new files; the helper schema enums first leaked an internal doc comment into the tool schema, reworded to agent-facing text.)

## Commits

- 4213a73 feat(mcp): digiplot-mcp headless stdio server (ticket 05)

## Time Spent

13m (ticket-start.js to ticket-complete.js)
