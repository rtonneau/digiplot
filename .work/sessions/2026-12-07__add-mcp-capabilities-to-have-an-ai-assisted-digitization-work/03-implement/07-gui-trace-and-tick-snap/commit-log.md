# Ticket 07: gui-trace-and-tick-snap

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check`: clean. `cargo clippy --all-targets -- -D warnings`: no warnings. `cargo test`: all pass (digiplot 75, digiplot-core 194, plus the other targets: 1, 17, 4). The ticket's `cargo test -p digiplot` is part of that run.
Startup check: built `target/debug/digiplot.exe`, ran it on a copy of an earlier scratch Project (`.scratch/tests/.../07-run.digiplot`) for 8 s: no panic or stderr, killed by timeout (the window and Dataset panel built from the .slint without error; not inspected visually). The run added one Recent Projects entry; settings.json was restored to its byte-identical earlier copy.

## Review Notes

Base: 9b8ccf92b482240824706ec5962d2059f7cbeda9. Pre-existing changes: none (clean tree). Mode: delegate (implementer sonnet, effort medium).

Trace control (Datasets panel, above the colour editor): kind ComboBox (Line/Markers), N field (default "20" = DEFAULT_POINTS; empty also means the default), Trace button. `Ctx::trace` parses N (whole number >= 1, else status-line error), asks a rfd Yes/No dialog if the active Dataset has Points, then `App::auto_trace` runs `Operation::AutoTrace` through `apply_with_image` on the Session History: one undo step, colour is the Dataset's, refusals (no Calibration, nothing matched, ...) are shown as `Refused: <OpError>` in the status line. The agent path in control.rs is untouched.
Tick snap: `state::snap_calibration(slot, at, zoom, alt, axes)`. Choice: X1/X2 snap only the pixel x (the coordinate they read) and keep the click's y; Y1/Y2 snap only y and keep x. Radius = 8 screen px / zoom in image px (SNAP_RADIUS). Alt at the button release (new `alt` argument of the canvas `drag-end` callback, from `e.modifiers.alt`) disables it. Detection is cached in `Session.axes` with the Crop region it was run for, recomputed lazily at a Calibration click when the Crop region differs; the image never changes within a Session. The snapped position also shows in the status line ("placed at px ...").
Unit tests (state.rs): inside/outside radius at zoom 1, 2, 0.5, Alt, no detection, per-slot coordinate; trace kind and N parsing.
Not covered by tests: the Slint wiring and the dialog (checked only by the startup run).

Parent acceptance (no independent reviewer: GUI-local wiring over core paths already reviewed in tickets 03, 04 and 06; the snap decision and N/kind parsing are unit-tested in state.rs): parent re-ran fmt --check, clippy -D warnings and cargo test (75 + 194 + 1 + 17 + 4, 0 failed).
- One unrelated flake seen once in the full run: digiplot-mcp `remote::tests::with_no_window_a_tool_says_how_to_start_one` (ticket 06) freed an ephemeral port then connected, and a parallel test can take that port. Not reproduced in 14 repeat runs; parent made the test try up to five fresh ports (crates/digiplot-mcp/src/remote.rs, test only), committed with this ticket.
- Visual check: the parent launched the window on 07-run.digiplot but could not capture it (CopyFromScreen got the desktop, PrintWindow a blank GPU surface); the Trace panel's look is unverified by eye. The launch's Recent Projects entry was removed by restoring settings.json from a backup taken just before.

## Blockers / Challenges

None. (Clippy flagged one `&*` reborrow, fixed. A first `cargo run` under `timeout` killed the compile; rebuilt first, then ran the binary.)

## Commits

- 2f8d882 feat(ui): Trace control and tick snap in the Calibration run (ticket 07)

## Time Spent

8m (ticket-start.js to ticket-complete.js)
