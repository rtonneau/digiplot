# Ticket 06: live-control-port

**Model:** heavy
**Model (Jev):** opus-5.5 (confidence 0.68)
**Effort:** xhigh

**Acceptance Criteria:**
- [ ] `digiplot --control <port>` (optionally together with a Project folder argument) listens on 127.0.0.1:<port>; each JSON-line request (an Operation or a query: state, view, detect_axes, image_colours, undo, redo, save, export, open/new project) runs on the UI thread through the app's History, refreshes the window, and returns a JSON-line reply.
- [ ] The dispatcher (request → change on the app's History/state → reply) is a Slint-free function, unit-tested; agent edits are undoable with Ctrl+Z and mark the Project dirty.
- [ ] `digiplot-mcp --connect <port>` uses a remote executor speaking that protocol; the same tools work; a clear error when nothing listens.
- [ ] The GUI's save uses the two-writer guard and asks before overwriting a `project.json` changed on disk.
- [ ] A test runs the remote executor against an in-process listener driven by the dispatcher (no window).

**Files to Touch:**
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/control.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-mcp/src/main.rs`
- `crates/digiplot-mcp/src/remote.rs`

**Verification Step:**

Run:
```bash
cargo test --workspace && cargo clippy --all-targets -- -D warnings
```

Expected:
All tests pass, including the dispatcher and remote-executor tests; no clippy warnings.

**Notes:**

The protocol types (request/reply enums) belong in `digiplot-core` (serde only) so both sides share them. Listener thread → `slint::invoke_from_event_loop` → reply over a std channel. Localhost only, no auth. Default port 7994.
