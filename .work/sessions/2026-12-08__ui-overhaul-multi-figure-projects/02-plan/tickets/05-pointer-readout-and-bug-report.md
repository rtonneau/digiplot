# Ticket 05: pointer-readout-and-bug-report

**Model:** medium
**Model (Jev):** sonnet-5.5 (confidence 0.39)
**Effort:** medium

**Acceptance Criteria:**
- [ ] A readout to the right of the Navigate/Crop/... mode buttons shows `px X, Y` (integer pixels, full-image space) while the pointer is over the image, and is empty otherwise.
- [ ] With a complete Calibration (Rotation correction respected), it also shows `x … y …`: 4 significant digits, in scientific notation when |v| ≥ 1e4 or 0 < |v| < 1e-3.
- [ ] A pure, unit-tested function in `state.rs` produces the readout text.
- [ ] Help ▸ Report a bug opens `https://github.com/rtonneau/digiplot/issues/new`. The URL has an empty `title`, and a URL-encoded `body` prefilled with the digiplot version, the OS, and the last error message if any.
- [ ] A unit test checks the URL building (encoding, fields).

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/src/state.rs`
- `crates/digiplot/Cargo.toml`

**Verification Step:**

Run:
```bash
cargo test -p digiplot readout && cargo test -p digiplot report_url && cargo clippy --all-targets -- -D warnings
```

Expected:
`test result: ok`, with the `readout_*` tests (pixels only, calibrated, scientific both ways, off-image) and the `report_url_*` tests listed. clippy is silent.

**Notes:**

The canvas already reports pointer moves (for the Loupe). The value comes from the Figure's Calibration mapping in core. The last error is the status text shown while `status-error` was set. Prefer an existing dependency to open the browser; else add `open`, or use `cmd /c start ""` with the URL quoted (careful with `&` on Windows).
