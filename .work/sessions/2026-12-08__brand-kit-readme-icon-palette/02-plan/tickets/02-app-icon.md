# Ticket 02: app-icon

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `digiplot.exe` embeds `assets/brand/icon.ico` on Windows through a Windows-only mechanism in `crates/digiplot/build.rs`; other targets build unchanged.
- [ ] `AppWindow` has `icon:` set from the brand icon PNG.
- [ ] The About dialog shows the brand logo (dark-scheme logo on dark, light logo on light, or the icon) next to the Slint attribution, which stays.
- [ ] fmt, clippy `-D warnings` and tests pass.

**Files to Touch:**
- `crates/digiplot/Cargo.toml`
- `crates/digiplot/build.rs`
- `crates/digiplot/ui/app.slint`
- `Cargo.lock`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build -p digiplot && powershell -NoProfile -Command "(Get-Item target/debug/digiplot.exe).VersionInfo.ProductName; Add-Type -AssemblyName System.Drawing; [System.Drawing.Icon]::ExtractAssociatedIcon((Resolve-Path target/debug/digiplot.exe)).Size"
```

Expected:
All checks pass, and an icon of non-zero size is extracted from the exe (not the generic default icon size check alone: also confirm the resource exists, e.g. the exe is larger than before or `winresource` ran in the build log).

**Notes:**

Prefer `winresource` (target-specific build-dependency under `[target.'cfg(windows)'.build-dependencies]`, and `#[cfg(windows)]` in build.rs; use `CARGO_CFG_TARGET_OS` at runtime if cross-compiling matters). Needs network to fetch the crate; if unavailable, report. Reference `@image-url` paths relative to the .slint file (`../../../assets/brand/icon.png`). Window `icon` accepts an image property. Rerun-if-changed for the ico.
