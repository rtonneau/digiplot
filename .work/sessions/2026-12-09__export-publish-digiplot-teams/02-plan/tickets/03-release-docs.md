# Ticket 03: release-docs

**Model:** fast
**Effort:** low

**Acceptance Criteria:**
- [ ] `docs/release.md`: the checklist: merge the work; `/gps release --version 0.1.0` (changelog merge, tag); write `packaging/release-notes/<version>.txt` before the release commit for later versions; pilot: `scripts/package-windows.ps1 -Untagged`, copy only `target\release\digiplot.exe` to a colleague's Windows PC, open a PNG, calibrate its axes, export a CSV; then on the tag `scripts/package-windows.ps1 -Publish -PublishDir "<Teams folder>" -GitHub`; tell colleagues to download the ZIP, extract it locally and double-click `digiplot.exe`. Includes the flag reference, the cargo-about install command, and when to consider an installer (Start menu shortcuts, `.digiplot` file associations, IT-managed deployment).
- [ ] README Build section mentions `--locked`, the static CRT and `docs/release.md`; Licence section points to `LICENSE-MIT`, `LICENSE-APACHE` and the generated third-party notices.
- [ ] AGENTS.md Layout lists `scripts/package-windows.ps1`, `packaging/` and `docs/release.md`.

**Files to Touch:**
- `docs/release.md`
- `README.md`
- `AGENTS.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass; the docs match the script's actual flags and messages.

**Notes:**

The user's Teams path may appear in `docs/release.md` as an example of `-PublishDir`, not as a default. Keep the docs short and in the README's existing style.
