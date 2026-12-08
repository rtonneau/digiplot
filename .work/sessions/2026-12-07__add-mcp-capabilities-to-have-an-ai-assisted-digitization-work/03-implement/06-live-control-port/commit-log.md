# Ticket 06: live-control-port

**Status:** ✅ Done

## Local Test Result

Verification Step plus the AGENTS.md checks, run after the last edit (evidence: `.scratch/tests/2026-12-07__add-mcp-capabilities-to-have-an-ai-assisted-digitization-work/evidence/06-verification.txt`):

```
$ cargo fmt --check
fmt: clean
$ cargo clippy --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s)
$ cargo test --workspace
digiplot (GUI) unit tests        71 passed (63 before + 8 control.rs)
digiplot-core unit tests         192 passed (181 before + 11 control.rs)
digiplot-core literarthur_import 1 passed, 1 ignored (unchanged)
digiplot-mcp unit tests          17 passed (12 before + 5)
digiplot-mcp tests/mcp_stdio.rs  4 passed (1 before + 3)
0 failed
```

The timing-dependent network tests (core control, GUI control, digiplot-mcp) were run 5 more times in a row: all passed each time.

Live smoke run of the real window (no test can reach the Slint wiring): `target/debug/digiplot.exe --control <port>` started, then driven through `digiplot-mcp --connect <port>` over MCP stdio by `06-live-smoke.py` and `06-live-title.py` in the scratch dir (evidence `06-live-smoke.txt`, `06-live-title.txt`), then the GUI was killed. Results: instructions carry the Live paragraph; `project_state` without a Project gives the hint; new_project, add_dataset, add_points, undo, redo, set_crop, view (image + info), detect_axes, image_colours and save all ran on the UI thread and replied; `unsaved` was true after the edits and absent after save; project.json on disk held what the agent saved; export without a Calibration and open_project on a missing folder were refused with their reasons. The window title read `digiplot (control port N)`, then `02-agent-view - digiplot (control port N)`, then `02-agent-view* - …` after the agent's edit, then back to no `*` after the agent's save. A second digiplot-mcp got the "Control port is busy" error. The smoke runs added the scratch Projects to the user's Recent Projects (`%LOCALAPPDATA%\digiplot\settings.json`); I removed exactly those two entries afterwards.

## Review Notes

Base: 4ccbdb17d8fa1e18ba28989374d5fd69eb7e693f. Pre-existing changes: none (clean tree). Mode: delegate (implementer opus, effort xhigh). Carried from ticket 05 review: (1) INSTRUCTIONS/refusal text already name --control/--connect, make them true; (2) mode-specific wording (Headless saves at once; Live marks dirty, saved by save tool or user) needs an Executor hook or neutral text; (3) optional: test --project startup.

Changed files: new `crates/digiplot-core/src/control.rs`, `crates/digiplot/src/control.rs`, `crates/digiplot-mcp/src/remote.rs`; modified `crates/digiplot-core/{Cargo.toml, src/lib.rs}`, `Cargo.lock` (base64 0.22 in core, already in the lock), `crates/digiplot/src/main.rs`, `crates/digiplot-mcp/src/{main.rs, tools.rs, headless.rs}`, `crates/digiplot-mcp/tests/mcp_stdio.rs`. `ops.rs` (listed in the ticket) is untouched: the protocol got its own core module `control.rs`, which uses `Operation`/`OpOutcome`/`ProjectState` from ops.rs.

Design, as built:
- Core `control.rs` (serde + std only; no Slint, rmcp or tokio): `Request` (`{"request": "<name>", ...}`: hello, open_project, new_project, state, apply {op}, view, detect_axes, image_colours, undo, redo, save, export) and `Reply` (`{"<kind>": result}` or `{"error": "..."}`; `Project` boxed for clippy's large_enum_variant). JSON lines, one reply per request. The results shared by both modes moved here from `tools.rs`: `ProjectInfo` (+ `unsaved`, Live only, left out of JSON when false), `ViewRequest`, `View` (PNG bytes as base64 text, `View::render` = agent view + PNG encoding), `Step`, `Saved`, `Exported` (`Exported::write` = Export + Overlay + digitise line). `Hello` carries app, version and a protocol number. `DEFAULT_PORT` 7994. Headless now calls `View::render` and `Exported::write` too, so both modes and the window produce the same results.
- Window side: `bind(port)` on 127.0.0.1 only; `serve(listener, handler)` takes one client at a time on a background thread. A second client gets a "Control port is busy" error line: the server reads its first line before writing the error, and drains after, so closing does not reset the connection and lose the line. A line that is not a request, or a first request other than `hello`, gets an error reply and the connection is closed (parent correction pass 1; originally the connection stayed open).
- Client side: `Remote` (std TCP) connects on first use and greets the window with `hello` each time (a non-digiplot program on the port or a protocol mismatch is named). It reconnects when the window closed the connection (a non-blocking peek before each request). Read and write timeouts default to 30 s, connect timeout 5 s. A timed-out request drops the connection, so a late reply cannot answer the next request, and the message says the request may still be applied. A timed-out hello says nothing was sent. Paths are made absolute on the client side, because the window's working directory differs. Its methods are the `Executor` methods; `digiplot-mcp/src/remote.rs` implements `Executor` for it (each method delegates) plus `mode()`. Remote lives in core so the GUI crate's tests can drive the real executor type without linking rmcp/tokio, and digiplot-mcp's tests don't link Slint.

Against the Acceptance Criteria:
- AC1 `digiplot --control <port>` (also `--control=<port>`; bare `--control` = 7994; combinable with the folder argument in either order; parsing in `control::parse_command_line`, errors go to the status line because release builds have no console). `main.rs` binds and calls `serve(listener, on_ui_thread)`. `on_ui_thread` answers `hello` on the listener thread, so connecting works while a dialog is open. Other requests go to the UI thread through `slint::invoke_from_event_loop` (checked in i-slint-core 1.19.1 `api.rs`: thread-safe, runs on the event-loop thread, returns `EventLoopTerminated` after the loop ends). The UI thread reaches the App through a thread-local `Ctx`. `Ctx::agent` defers like `Ctx::update` when the App is borrowed, runs `control::dispatch`, follows its `Change` in `App::after_agent`, calls `push` (the existing refresh), and sends the reply back over a std mpsc channel. `after_agent` follows each Change like the window's own paths: `Edited` drops a drag in progress and the selected Point (indices may move), normalises the selection, refreshes the Calibration panel or run when the Calibration changed, and re-frames when the Crop changed. `Loaded` goes through `App::show_session`, now shared with the user's Open. The status line reports agent actions ("Agent: … Ctrl+Z undoes it."). The title shows `(control port N)`. Nothing changes without `--control`, except Save, which now uses the two-writer guard (AC4).
- AC2 `crates/digiplot/src/control.rs::dispatch(&mut Option<Session>, Request) -> Handled { reply, change, status }` has no Slint. `Session` stays in main.rs (Slint-free; now holds `file: ProjectFile` instead of `folder`, with `Session::new` and `folder()`). Each Operation goes through `apply_with_image` with the window's decoded image (auto_trace works live), so it is one History step. Undo/redo requests step the same History, so they also take back the user's own last change. Unit tests: one undo step that `history.undo()` (what Ctrl+Z calls) takes back; the project is dirty and `unsaved` until saved; Change flags for crop and calibration; a no-op or refused request leaves the History equal to before; undo/redo messages; save; open/new never drop unsaved changes (refused with a hint); the same folder is kept or, when clean and changed on disk, reloaded; queries and auto_trace read the window's image; export writes both files with absolute paths.
- AC3 `digiplot-mcp --connect [<port>]` (`--connect=<port>` too; with `--project` it is refused with a pointer to `digiplot --control <port> <folder>`). All 22 tools run unchanged over `Remote`. Nothing listening gives "no digiplot window listens on 127.0.0.1:N: start one with `digiplot --control N` …", tested in core, in remote.rs and over stdio.
- AC4 GUI Save (button, menu, Ctrl+S): `Ctx::save` checks `changed_on_disk` and asks with an rfd MessageDialog (Yes = `save_overwriting`, No = file left as is, the window stays unsaved, the status says how to reload). The check runs outside `update`, because a modal dialog must not open while the App is borrowed. `App::save(overwrite)` keeps the stamp in step through `ProjectFile`. If the file changes between the check and the write, the save is refused and the status says so. The agent's `save` never overwrites: on a changed file it returns an error telling the agent to ask the user to save from the window. Tested in the dispatcher; the dialog itself was not exercised (it needs a click).
- AC5 `control::tests::the_remote_executor_drives_the_dispatcher_over_the_control_port` (GUI crate) runs the real `Remote` against an in-process `serve` whose handler is `dispatch` on a shared Session. No window. It covers new_project, add_dataset, auto_trace, unsaved state, view, detect_axes, image_colours, Ctrl+Z through the window's History seen by the agent, redo, save, undo, export refusal and open refusal. `remote.rs` tests check that the MCP executor forwards one request per call after one hello and makes paths absolute. Core tests cover nothing-listening, busy, timeout and reconnect, a dropped connection, a non-digiplot listener, and the hello timeout.

Ticket 05 review items:
- (1) The `--control`/`--connect` advice in the Headless refusal and instructions is now true.
- (2) The `Executor::mode()` hook returns `Mode::Headless` or `Mode::Live { port }`; `get_info` builds the instructions as the common workflow plus a mode paragraph. Live says: one undo step per change, `unsaved` until save, undo takes back the window's last change whoever made it, open/new are refused while unsaved, how to start the window. The save/undo/redo/export/open_project descriptions use neutral wording that covers both modes. The export notes add "the window has unsaved changes …" when `unsaved`. Tests: `instructions_follow_the_mode`, `export_notes_say_when_the_window_has_unsaved_changes`, plus stdio checks of the instructions in both modes.
- (3) Done: `opens_the_project_given_at_start` (stdio, `--project`).

Changed after my own review: `hello` is answered on the listener thread, and a hello timeout now says nothing was sent. The busy message also covers a request of a client that gave up and is still running in the window. `Ctx::save` defers instead of panicking when the App is borrowed.

Remaining gaps and limits:
- The GUI's overwrite dialog and the real Ctrl+Z key in the window were not clicked or pressed in a test. The History path they use is tested, and the title, refresh and reply path was checked live.
- If the user's own modal dialog is open when a request arrives, whether it runs at once or after the dialog depends on winit's re-entrancy. Either way the client's 30 s timeout bounds the wait. A request applied while the user's "Discard unsaved changes?" dialog is open is lost if the user then says Yes.
- One client at a time. No authentication (localhost only, as designed). No line-length cap on requests.
- docs/mcp.md is ticket 08.

Independent review (opus, fresh context, base 4ccbdb1, stable diff): AC1-AC5 met, no deadlock found; 1 P2, 2 P3.
- P2 core control.rs `serve_client`: invalid lines get an error reply and the connection stays open, no `hello` required, so a browser `fetch` POST to 127.0.0.1:7994 could smuggle Request lines in its body (cross-protocol). Correction pass 1 (parent, inline): require `hello` as the first line and close the connection on any line that is not a valid Request.
- P3 GUI control.rs agent `save` refusal always says "the window keeps its changes": correction pass 1: branch on dirty; clean window -> advise open_project to reload.
- P3 networking (bind/serve/Remote) in digiplot-core departs from the ticket note and ADR 0005's intent: accepted as sound (std only, needed for AC5's real-client test); recorded in ADR 0005.
Recovery/correction count: 1 (this pass).

Re-review (opus, fresh context, base 4ccbdb1): P2 and both P3 confirmed fixed, cross-protocol vector closed (HTTP request line can never parse as a Request; CRLF, blank lines, TLS ClientHello checked), Remote/busy/reconnect paths unaffected. One P3: `serve` and module docs did not state the hello-first/close rule: fixed by the parent. Gaps: clippy after the correction and repeats of the three new network tests: parent ran clippy -D warnings (clean, evidence/06-parent-clippy.txt) and the control tests 5 times (evidence/06-parent-repeat.txt).
Acceptance: AC1-AC5 met, corrections re-reviewed, verification re-run; remaining accepted limits: no idle read timeout / line cap on the single client slot (localhost, no auth, by design); overwrite dialog and real Ctrl+Z only smoke-tested.

## Blockers / Challenges

None blocking. Problems met and fixed on the way:
- Crate boundaries: the AC's "remote executor against an in-process listener driven by the dispatcher" needs the executor and the GUI dispatcher in one test process, but both crates are binaries. I put the protocol client `Remote` in digiplot-core, with `impl Executor for Remote` in digiplot-mcp. The GUI crate's test then drives the real executor type, without making a GUI lib target or linking rmcp/tokio into the GUI or Slint into digiplot-mcp.
- serde ignores extra fields on unit variants of an internally tagged enum even with `deny_unknown_fields` (the same holds for `Operation::ClearCrop`). The strictness test now uses a struct variant.
- clippy `large_enum_variant` on `Reply`: `Project` is boxed.
- Tooling: one scripted edit's anchor did not match because a backslash at a line end in a bash heredoc became a Python line continuation. The script asserted the match and stopped, so nothing was half-applied, and I redid those edits with the Edit tool.

## Commits

- 5250e36 feat(live): control port in the window and digiplot-mcp --connect (ticket 06)

## Time Spent

39m (ticket-start.js to ticket-complete.js)
