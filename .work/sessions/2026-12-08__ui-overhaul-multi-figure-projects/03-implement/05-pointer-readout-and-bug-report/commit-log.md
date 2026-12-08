# Ticket 05: pointer-readout-and-bug-report

**Status:** ✅ Done

## Local Test Result

`cargo test -p digiplot readout` (4 passed), `cargo test -p digiplot report_url` (2 passed), `cargo clippy --all-targets -- -D warnings` (silent), `cargo fmt --check` (clean), full `cargo test` (all ok: 117 digiplot, 304 core, 22 + 5 mcp). Not run: the GUI itself (no visual check of the readout position or the menu item).

## Review Notes

- Readout: `state::readout_text` / `readout_value` (pure, tested). It replaces the old status-bar cursor text; the Text now sits in the mode-button row, after Fit. `px X, Y` is the floored full-image pixel; `x .. y ..` uses `Calibration::to_value` (Rotation correction handled in core). Empty when the pointer is off the image.
- Format: 4 significant digits, `d.ddde<exp>` (e.g. `1.235e4`, `5.000e-4`) when |v| >= 1e4 or 0 < |v| < 1e-3 (decided after rounding).
- Bug report: `state::report_url` (empty title, encoded body with version, OS, last error) and Help > Report a bug; `App.last_error` is set in `error()`. The browser is opened by `rundll32 url.dll,FileProtocolHandler` on Windows (no shell, so `&` is safe), `open` / `xdg-open` elsewhere; no new dependency, Cargo.toml untouched.


**Parent review (base 5d8ebf78ce69280a776baf05b1719b6f6529d126):** no independent reviewer: a localized, low-risk GUI change (pure, unit-tested readout and URL functions, a menu item, a Slint row); the parent inspected report_url and the browser opener (rundll32 with an argument list, no shell, so `&` is safe). The parent re-ran fmt, clippy and the full cargo test: all ok. Accepted. Known gap: the GUI was not run by hand (the readout position and the menu item were not checked visually).

## Blockers / Challenges

One test used an exact rounding tie (12345 gives 1.234e4, round-half-even); changed it to 12346.

## Commits

- 7a1dd21 feat: pointer readout and Help > Report a bug (ticket 05)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
