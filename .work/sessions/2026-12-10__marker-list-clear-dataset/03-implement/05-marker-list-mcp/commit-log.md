# Ticket 05: marker-list-mcp

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot-mcp && cargo test -p digiplot && cargo clippy --all-targets -- -D warnings && cargo fmt --check` -> exit 0. digiplot-mcp: 28 unit + 7 mcp_stdio passed (new `headless_marker_list_detects_boxes_removes_and_turns_into_points`); digiplot: 111 passed (new `control::tests::detect_markers_reads_the_windows_image_through_the_control_port_path`); clippy and fmt silent. Log: .scratch/tests/2026-12-10__marker-list-clear-dataset/verify.log.

## Review Notes

Parent: base 445ad80a0a8927ad5c4d22afabfca612456685e1; working tree clean before the ticket; recovery passes used: 0.

Five tools in tools.rs (detect_markers, list_markers, add_marker, remove_marker, markers_to_points), in the tool-name list and the mcp_stdio exact-names assertion. The four Operation tools go through the generic `apply`, so headless.rs and remote.rs needed no change (the image is already supplied to apply_with_image in both modes). list_markers reads the executor's state (works headless and live) and returns index, px/py, x/y when calibrated, kind detected|boxed. docs/mcp.md: tool table, per-Figure list, workflow step 7. INSTRUCTIONS text mentions the tools. No review rounds yet.

Independent review (public MCP tools), base 445ad80: all criteria met; one P3, a stray literal `
` in the INSTRUCTIONS string (tools.rs:144). Correction pass (parent, inline, recovery count 1 of 1): replaced it with the `\` continuation and rewrapped. Re-verified: digiplot-mcp 28 + 7, digiplot 111 passed, clippy and fmt clean. A string-only fix, so no re-review. Accepted.

## Blockers / Challenges

None. headless.rs and remote.rs are untouched because the wiring is generic. Live coverage is the Control-port dispatch test for detect_markers (plus add_marker selecting the listed marker); list_markers live reuses the Request::State path.

## Commits

- acd25e6 feat: MCP tools for the Marker list (ticket 05)

## Time Spent

11m (ticket-start.js to ticket-complete.js)
