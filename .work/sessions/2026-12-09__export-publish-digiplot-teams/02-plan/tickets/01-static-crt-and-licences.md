# Ticket 01: static-crt-and-licences

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `.cargo/config.toml` sets `rustflags = ["-C", "target-feature=+crt-static"]` for `[target.x86_64-pc-windows-msvc]`, with a comment pointing to ADR 0010.
- [ ] `cargo build --release --locked -p digiplot` succeeds and `target\release\digiplot.exe` no longer depends on `VCRUNTIME140.dll` (checked with `dumpbin /dependents` or an equivalent PE import check).
- [ ] `LICENSE-MIT` and `LICENSE-APACHE` exist at the repo root with the standard texts (MIT: Copyright (c) 2026 Romain Tonneau).
- [ ] `about.toml` and `about.hbs` at the repo root; `cargo about generate -m crates/digiplot/Cargo.toml about.hbs -o <file>` (or the equivalent invocation that covers only the `digiplot` binary's dependency tree) produces an HTML file listing every third-party crate licence, Slint under its Royalty-free licence (not GPL).
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` pass.

**Files to Touch:**
- `.cargo/config.toml`
- `LICENSE-MIT`
- `LICENSE-APACHE`
- `about.toml`
- `about.hbs`

**Verification Step:**

Run:
```bash
cargo build --release --locked -p digiplot && cargo about generate -m crates/digiplot/Cargo.toml about.hbs -o .scratch/tests/2026-12-09__export-publish-digiplot-teams/third-party.html && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All commands succeed; the HTML file exists and names Slint's Royalty-free licence; the exe's imports do not include VCRUNTIME140.dll.

**Notes:**

Install cargo-about with `cargo install cargo-about --locked` if missing. Slint crates are dual GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0; check how cargo-about handles that expression and make the output state the Royalty-free licence (ADR 0001). Do not touch digiplot-core. Keep the HTML template plain and readable.
