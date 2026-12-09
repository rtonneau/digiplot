# Implementation Plan

**Session:** export-publish-digiplot-teams
**Date:** 2026-12-09T10:41:23.391Z
**Estimated effort:** 3 hours

## Strategy

Lay the build and licence foundation first (static CRT, the project's own licence files, cargo-about config), then the packaging script and the files it ships (START-HERE, release notes), then the docs that tell the user how to release and publish. Each ticket leaves `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` passing.

## Tickets Overview

- **Ticket 1:** Static CRT for MSVC builds, LICENSE-MIT/LICENSE-APACHE, and cargo-about config (`about.toml`, `about.hbs`) that generates THIRD-PARTY-LICENSES.html from Cargo.lock.
- **Ticket 2:** `scripts/package-windows.ps1` with its preconditions, staging, ZIP, release notes, `-Publish -PublishDir` and `-GitHub`; plus `packaging/START-HERE.txt`, `packaging/release-notes/0.1.0.txt` and `/dist/` in `.gitignore`.
- **Ticket 3:** `docs/release.md` checklist, README Build and Licence sections, AGENTS.md layout line.

## Sequencing Rationale

The script (2) calls cargo-about with the config from (1) and ships the licence files from (1). The docs (3) describe the script's real flags and behaviour, so they come last.

## Risks & Mitigation

- **Risk:** cargo-about rejects a licence in the dependency tree (Slint's GPL-3.0-only OR LicenseRef-Slint-Royalty-free... expression, or an unusual one) → **Mitigation:** run `cargo about generate` on the current Cargo.lock and list exactly the licences accepted; for Slint crates, accept the royalty-free licence via a clarification or `accepted` entry, never GPL.
- **Risk:** `+crt-static` breaks a dependency build (e.g. a C build script) → **Mitigation:** full `cargo build --release --locked` and `cargo test` in ticket 1; if it breaks, stop and report rather than drop the setting silently.
- **Risk:** the script's dirty-tree check blocks its own verification → **Mitigation:** commit the ticket's files before running the verification, or verify on a clean tree.
- **Risk:** the publish path contains non-ASCII characters (`Université`) → **Mitigation:** PowerShell 7 with `-LiteralPath`, script saved as UTF-8; test `-Publish` against a temp folder with an accented name.

## Assumptions

- PowerShell 7 (`pwsh`) is the shell for the script; Windows x64 with the MSVC toolchain.
- cargo-about is installed as a developer tool (`cargo install cargo-about --locked`); the script checks for it and explains how to install it.
- `gh` is authenticated for `-GitHub`; it is not exercised against the real repo in this session (no release exists yet).
- The copyright holder in LICENSE files is the git author, Romain Tonneau; year 2026.
