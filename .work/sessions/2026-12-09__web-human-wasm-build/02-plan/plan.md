# Implementation Plan

**Session:** web-human-wasm-build
**Date:** 2026-12-09T12:01:40.385Z
**Estimated effort:** 3 weeks

## Strategy

First make `digiplot-core` the shared engine for both front ends. Then add the Project file, then the WASM binding, then build the web UI in slices, and deploy last. Tickets 01–05 are Rust-only and leave the desktop app behaving exactly as before. They are checked by `cargo fmt`/`clippy`/`test` (the baseline is 602 passing tests at 321b63a) and, from 01 on, by the no-default-features core build, clippy and tests for `wasm32-unknown-unknown`. Golden fixture Projects (made in 01) pin the Export bytes LiterArthur imports today. The web tickets (07–10) each finish with `npm run build`, Vitest and a Playwright end-to-end suite run in Chromium, Firefox and WebKit, which grows with each slice. Ticket 11 wires GitHub Actions to Vercel. Blocker for the end-to-end deploy only: the user must create the Vercel project and add the `VERCEL_TOKEN`, `VERCEL_ORG_ID` and `VERCEL_PROJECT_ID` repo secrets. The repo has no `.github/workflows` yet.

## Tickets Overview

- **Ticket 1:** `digiplot-core` features `fs`, `control`, `agent`; in-memory Project, image and export API; golden fixture Projects; core builds, lints and tests for wasm32 without default features.
- **Ticket 2:** Move the UI-free interaction logic (`state.rs`, `view.rs`) into `digiplot_core::editor` as a pure refactor.
- **Ticket 3:** Extract the Tab/Session model from `tabs.rs` into `digiplot_core::editor::session` behind the unchanged desktop `Tab` API, still folder-backed only.
- **Ticket 4:** Add the session storage abstraction: a `Storage` trait with the desktop folder implementation and a core in-memory implementation.
- **Ticket 5:** Project file: core reads and writes `.digiplot.zip` with safety limits, and the desktop gains Open Project file and Save as Project file, including drop.
- **Ticket 6:** `crates/digiplot-wasm`: a wasm-bindgen API over the editor session (tabs, events, operations, scene, exports, Project file) with a Node test of the package.
- **Ticket 7:** `web/` scaffold (Vite, TS, Vitest, Playwright): shell, Tabs, Start page, open image by upload, paste and drop, canvas with zoom, pan, fit and crop.
- **Ticket 8:** Web Calibration, Points and Datasets, selection and nudge, undo/redo, Loupe, shortcuts.
- **Ticket 9:** Web Auto-trace in a Web Worker, Trace zones and Image colours, with a timing check against the desktop.
- **Ticket 10:** Web multi-figure Projects, metadata, downloads (JSON, CSV, Overlay, Export all as zip), Project file save and open, settings, and About with generated licences.
- **Ticket 11:** GitHub Actions CI and Vercel deploy (`--prebuilt`), `vercel.json`, `docs/web.md`.

## Sequencing Rationale

Tickets 01–04 move code into core before anything depends on it, so the binding (06) wraps the final shape. The session move is split into extraction (03) and the storage abstraction (04), so each is a reviewable step with the desktop green. The Project file (05) needs the in-memory API (01) and the storage abstraction (04) and serves both the desktop and the binding. Ticket 06 exposes the whole editor session. Tickets 09 and 10 add only the binding calls their own features need (a worker entry point for Auto-trace, Export all), so each change is reviewed with the UI that uses it. The web slices (07–10) follow the user's path: open, calibrate, pick, trace, export, save. Deploy (11) goes last.

## Risks & Mitigation

- **Risk:** Tickets 02–04 move about 6,000 lines of desktop logic and could change behaviour. → **Mitigation:** move code with its tests and change no logic in the same ticket, keeping 602 or more tests passing. Desktop modules re-export from core. For 02, the `main.rs` diff touches only `use` lines.
- **Risk:** Core dependencies don't build for wasm32, or feature-gated code isn't compiled in the configuration the web uses. → **Mitigation:** from 01 on, every Rust ticket runs `cargo clippy` and `cargo test` for `-p digiplot-core --no-default-features` besides the workspace checks.
- **Risk:** The Web app's Export drifts and breaks LiterArthur. → **Mitigation:** golden fixture Projects with pinned WPD JSON, CSV and Overlay PNG, checked through the folder path (01), the Project file path (05) and the wasm package in Node (06), and run in CI (11).
- **Risk:** Auto-trace is slow in the browser or freezes the tab. → **Mitigation:** run it in a Web Worker, use release WASM, and add a timing check against a desktop baseline on a large fixture (09).
- **Risk:** The Project file is a new input users upload, with unsafe paths or a zip bomb. → **Mitigation:** core rejects absolute or `..` paths and duplicate names, and caps entries, entry size and total uncompressed size, with tests (05).
- **Risk:** The Vercel deploy can't be verified without the user's secrets. → **Mitigation:** 11 validates the workflows (actionlint), runs a local `vercel build` with pipefail and checks the static output. The live deploy is reported as pending until the secrets exist.

## Assumptions

- Node.js 20+ and npm are available locally and in CI. wasm-pack is installed, and CI pins the wasm-bindgen CLI to the crate version in `Cargo.lock`.
- The `zip` crate with pure-Rust deflate builds for wasm32.
- Playwright's Chromium, Firefox and WebKit stand in for Chrome or Edge, Firefox and Safari. A final by-hand pass in real Safari is noted in `docs/web.md` as recommended, not automated.
- "Export all" on the web downloads one zip of the exports, because a browser can't write into a folder. This is the desktop's Export all adapted to downloads, not new scope.
- The Vercel Hobby plan's non-commercial terms fit a free research tool. The site is public static files with no serverless functions. The Web app uses no Slint, so it needs no Slint attribution.
