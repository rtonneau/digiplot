# Ticket 01: static-crt-and-licences

**Status:** ✅ Done

## Local Test Result

- `cargo build --release --locked -p digiplot`: Finished release (2m 19s).
- `dumpbin /dependents targetelease\digiplot.exe`: system DLLs only (kernel32, user32, gdi32, opengl32, dwrite, ...); no VCRUNTIME140.dll, no api-ms-win-crt-*.
- `cargo about generate --locked --target x86_64-pc-windows-msvc -c about.toml -m crates/digiplot/Cargo.toml about.hbs -o .scratch/tests/.../01-third-party.html`: 230 KB HTML; Slint Royalty-free 2.0 section present; MIT 219, Unicode-3.0 26, Apache-2.0 12, BSD-3 2, BSL-1.0 2, Zlib 2, BSD-2 1, ISC 1; no "GPL" anywhere. Only output: 12 expected `LicenseRef-Slint-Royalty-free-2.0 has no license file` warnings.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: clean. `cargo test`: 200 + 367 + 1 + 28 + 6 passed, 0 failed.

## Review Notes

Base: c472f149b49b54bc83587c5b9625bec964ee2fc2; pre-existing changes: only the session's own .work files. Inline mode.

All five criteria met. Deviations from the ticket text: the cargo-about invocation adds `--locked --target x86_64-pc-windows-msvc -c about.toml` (target filter keeps Linux/macOS-only crates out of the Windows notices; `-c` because the default config path is the manifest root). Inline assessment, no independent reviewer: the Ticket review policy is `risk`; no security, migration or public API change, and the verification ran.

## Blockers / Challenges

- `cargo install cargo-about --locked` installs nothing in 0.9.3; it needs `--features cli` (docs must say `cargo install cargo-about --locked --features cli`).
- cargo-about 0.9.3 drops the text of `LicenseRef-*` licences even with a `[crate.clarify]` entry and a matching checksum (the filter in generate.rs skips clarified files whose expression names the LicenseRef). Instead of relying on it, about.hbs carries the Slint Royalty-free 2.0 text (from slint-1.19.1/LICENSES/) as a fixed section; about.toml explains why. On a Slint licence change the template must be updated by hand.

## Commits

- 8a651dc build: static CRT, licence files and cargo-about notices (ticket 01)

## Time Spent

13m (ticket-start.js to ticket-complete.js)
