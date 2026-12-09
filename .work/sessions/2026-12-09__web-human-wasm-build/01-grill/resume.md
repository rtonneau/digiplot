# Session: web-human-wasm-build

**Date:** 2026-12-09T11:38:13.304Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

digiplot is a native Windows desktop app (Slint). Colleagues must install the Windows Package to use it. We want a public **Web app** on Vercel, for human users only, with the same features as the desktop app minus the desktop-only and AI parts, so anyone can digitise a figure from a browser.

## Context & Constraints

- **Current behavior:** `crates/digiplot` is a Slint desktop binary. `main.rs` (5,186 lines), `state.rs` and `tabs.rs` mix the editing logic with synchronous `rfd` dialogs, `arboard`, Project folders on disk, Drafts under `%LOCALAPPDATA%`, `std::process::Command` and the Control port. `digiplot-core` holds the model and export but also `control.rs` (TCP and threads), `agent_view.rs` and folder-based `io.rs`.
- **Pain point:** none of this builds for `wasm32-unknown-unknown`, and there is no way to use digiplot without installing it.
- **Dependencies:** the desktop app must keep its behaviour. The WPD Export must stay byte-for-byte the same, because LiterArthur imports it (`docs/literarthur-interface.md`). LiterArthur-facing behaviour stays in `digiplot-core`. `digiplot-mcp` and the Control port stay desktop-only.
- **Tech stack:** Rust 2024 workspace and Slint 1.19 for the desktop. For the web: wasm-bindgen, TypeScript, Vite, HTML `<canvas>`. Deployment: GitHub Actions and the Vercel CLI (`vercel deploy --prebuilt`) on a free Hobby account.

## Success Metrics

- `cargo build -p digiplot-core --no-default-features --target wasm32-unknown-unknown` succeeds, and `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` stay green on the desktop workspace after every ticket.
- In current Chrome, Edge, Firefox and Safari, a user can open an image (upload, paste or drop), use Tabs and multi-figure Projects, crop, calibrate (Snap, Shared origin, Rotation correction), pick Points in Datasets, use Loupe, undo/redo, Auto-trace with Trace zones and Image colours, and edit metadata. They can download the WPD JSON, CSV and Overlay PNG, and save and reopen a Project file (`.digiplot.zip`).
- A WPD Export from the Web app is byte-identical to the desktop's for the same Project (a core test over shared fixtures).
- The desktop app opens a Project file saved by the Web app and saves one the Web app opens.
- GitHub Actions deploys a Vercel preview for the PR and production from `main`. The site is public static files with no serverless functions.

## Architecture & Approach

- **Core features:** `digiplot-core` gets default features (`control`, `agent`, `fs`) covering `control.rs`, `agent_view.rs`, the folder I/O and `base64`. Under `--no-default-features` it compiles to WASM. A new in-memory API loads a Project and its images from bytes and returns exports as strings or bytes. No `SystemTime::now`, `Instant` or threads on the wasm path.
- **Editing logic into core (ADR 0011):** the UI-free editing state in `crates/digiplot/src/state.rs` and `tabs.rs` (tools, Calibration run, selection, undo wiring, Tab and session model) moves into `digiplot-core` as a pure refactor. The desktop drives it unchanged, checked by the existing tests.
- **Project file (ADR 0012):** a `.digiplot.zip` holding exactly the Project folder's contents. Core reads and writes it in memory. The desktop gains Open Project file and Save as Project file.
- **`crates/digiplot-wasm`:** a thin wasm-bindgen crate over core, with no behaviour of its own.
- **`web/`:** a TypeScript + Vite app that draws the image, overlays, Loupe and Trace zones on `<canvas>`, with DOM panels for Datasets, metadata, calibration values and settings. It is built in slices: shell and Tabs → image and crop → Calibration → Points and Datasets → Auto-trace and Trace zones → metadata and exports → Project file. Settings go in `localStorage`. Upload, download, paste and drag-drop only.
- **Deploy:** a GitHub Actions workflow builds `digiplot-wasm` (wasm-pack or wasm-bindgen-cli) and the Vite app, then runs `vercel deploy --prebuilt`: preview on PRs, `--prod` on `main`. Secrets: `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`.

## Assumptions & Trade-offs

- **Not in the Web app:** MCP, Control port, Agent view, the LiterArthur digitise command, Drafts, browser autosave, Recent Projects, Open folder, Move project, Open export folder and changed-on-disk checks. Closing the tab without saving a Project file loses the work.
- The web UI is a separate TypeScript app, not Slint compiled to WASM. The cost is a second UI to maintain. The benefit is a web-native UI, and because the shared editing logic lives in core, the two UIs can't drift in behaviour. The Web app doesn't use Slint, so it needs no Slint attribution.
- The Vercel Hobby plan is for non-commercial use. We assume a free research tool fits that.
- The URL is public. All processing happens in the visitor's browser, and nothing is uploaded.
- One session, one PR, with milestone tickets that each leave the desktop green.

## Open Questions

- Exactly which parts of `state.rs`/`tabs.rs` are UI-free enough to move, and which stay as desktop glue, will be settled in the plan after reading the code.
- wasm-pack versus wasm-bindgen-cli, and where the generated package sits in `web/`, will be decided at implementation.
- The user must create the Vercel project and add the three repo secrets before the deploy ticket can be verified end to end.

## Notes

- Glossary: added **Web app** and **Project file**. ADRs: 0011 (Web app: TypeScript UI over digiplot-core in WASM) and 0012 (Project zip as the interchange file).
- The user chose: separate non-Slint web UI, full desktop parity, Project file only (no autosave), GitHub Actions + `vercel --prebuilt`, modern browsers only, no Recent Projects on web, public URL, and one session with milestone tickets.
