# Session: export-publish-digiplot-teams

**Date:** 2026-12-09T10:37:10.763Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

Lab colleagues (LARN, Université de Namur) need digiplot on their Windows PCs. There is no way to hand it over today: no packaged build, no launch instructions, no licence notices, no release notes. The goal is a repeatable way to build a versioned ZIP (`digiplot-<version>-windows-x64.zip`) and put it, with a `Release notes.txt`, in the Teams folder "LARN-UR - digiplot - Extract data from plots" (synced locally under `D:\Université de Namur\...`).

## Context & Constraints

- **Current behavior:** `cargo build --release` gives `target\release\digiplot.exe`, linked to the dynamic MSVC C runtime (needs the VC++ redistributable). There are no LICENSE files, no release or tag (version 0.1.0 in Cargo.toml), and 11 changelog fragments waiting in `.work/changelog/`. The Slint Royalty-free attribution is already in Help > About (AboutSlint, ADR 0001).
- **Pain point:** a colleague's PC may lack the VC++ runtime; an unsigned exe downloaded from Teams triggers SmartScreen; the third-party crate licences are not reproduced anywhere; nothing tells a colleague how to start the app or what changed.
- **Dependencies:** keep the workspace licence MIT OR Apache-2.0 and the Slint attribution; the LiterArthur export format is untouched; `digiplot-core` unchanged. The release itself (changelog merge, tag v0.1.0) goes through `/gps release --version 0.1.0` after this session merges.
- **Tech stack:** Rust workspace (edition 2024, Slint 1.19 UI), PowerShell 7 for the packaging script, cargo-about for licence notices, `gh` CLI for the GitHub Release upload, `Compress-Archive` for the ZIP.

## Success Metrics

- `scripts/package-windows.ps1 -Untagged` on a clean tree builds with `cargo build --release --locked -p digiplot` and produces `dist/digiplot-0.1.0-windows-x64.zip` holding exactly `digiplot.exe`, `START-HERE.txt`, `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD-PARTY-LICENSES.html`, plus `dist/Release notes.txt` next to it.
- The packaged `digiplot.exe` does not import `VCRUNTIME140.dll` (static CRT), checked with `dumpbin /dependents` or an equivalent import check.
- The script refuses (non-zero exit, clear message) on: a dirty tree; HEAD not tagged `v<version>` without `-Untagged`; `-Untagged` combined with `-Publish` or `-GitHub`; a missing `packaging/release-notes/<version>.txt`; missing cargo-about; `-Publish` without `-PublishDir`; an existing same-version ZIP in the publish folder or GitHub asset without `-Force`.
- `-Publish -PublishDir <dir>` copies the ZIP and `Release notes.txt` into `<dir>` and moves older `digiplot-*-windows-x64.zip` files into `<dir>\Older versions\`.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` still pass.

## Architecture & Approach

- **`.cargo/config.toml`**: `[target.x86_64-pc-windows-msvc] rustflags = ["-C", "target-feature=+crt-static"]` (ADR 0010).
- **Licences**: `LICENSE-MIT` and `LICENSE-APACHE` at the repo root (copyright holder from git user / Cargo authors); `about.toml` (accepted licences of the dependency tree) and `about.hbs` (HTML template) for `cargo about generate`, producing `THIRD-PARTY-LICENSES.html` at package time.
- **`packaging/START-HERE.txt`**: bilingual, French first then English: extract the ZIP to a local folder (not run from inside the ZIP or from the Teams/OneDrive folder), double-click `digiplot.exe`, SmartScreen "More info > Run anyway" because the exe is unsigned, the basic workflow (open a PNG, calibrate the axes, pick points, export CSV), Help > Report a bug, where the licences are.
- **`packaging/release-notes/<version>.txt`**: hand-kept, bilingual (FR then EN), a few lines per version; `0.1.0.txt` written now. Copied as `Release notes.txt`; the script refuses a version without one.
- **`scripts/package-windows.ps1`**: params `-Untagged`, `-Publish`, `-PublishDir <path>`, `-GitHub`, `-Force`. Reads the version with `cargo metadata`; checks preconditions; builds; stages into `dist/digiplot-<version>-windows-x64/`; generates the licence HTML; zips with `Compress-Archive`; copies the release notes; then optional publish (Teams folder, older ZIPs to `Older versions\`) and optional `gh release upload v<version>` (`--clobber` only with `-Force`; the release must exist). No default publish path in the repo.
- **`.gitignore`**: add `/dist/`.
- **Docs**: `docs/release.md` (the checklist: merge, `/gps release --version 0.1.0`, pilot build with `-Untagged` and test the loose exe on a colleague's PC by opening a PNG, calibrating its axes and exporting a CSV, then `-Publish -PublishDir "<Teams folder>" -GitHub`, then tell colleagues to download, extract, double-click); README Build and Licence sections updated; AGENTS.md layout mentions the script.

## Assumptions & Trade-offs

- Portable ZIP over an installer until Start menu shortcuts, `.digiplot` file associations or IT-managed deployment are needed (ADR 0010).
- The exe is not code-signed: SmartScreen's warning is accepted and explained in START-HERE.
- Static CRT makes the exe slightly larger and applies to every MSVC build of the workspace, including dev builds.
- `digiplot-mcp.exe` is not in the ZIP.
- Release notes are hand-written per version (bilingual), not generated from the English CHANGELOG.
- Not done in this session: running `/gps release`, the pilot test on a colleague's PC, the actual publish to Teams and GitHub. Those are the user's steps after merge, listed in `docs/release.md`.
- cargo-about is a developer tool installed with `cargo install cargo-about --locked`; it is not a build dependency.

## Open Questions

- None blocking. The license list in `about.toml` is settled by running cargo-about on the current Cargo.lock.

## Notes

- Teams folder (example only, passed with `-PublishDir`, never committed as a default): `D:\Université de Namur\LARN-UR - digiplot - Extract data from plots`.
- The ZIP downloaded from Teams carries the Mark of the Web; extracting with Explorer propagates it to the exe, hence the SmartScreen step.
- Glossary: **Package**. ADR 0010: portable ZIP on Teams, static CRT, unsigned.
