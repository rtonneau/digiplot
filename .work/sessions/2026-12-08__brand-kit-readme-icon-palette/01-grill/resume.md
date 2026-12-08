# Session: brand-kit readme icon palette

**Date:** 2026-12-08T21:30:30.762Z
**Status:** Grill phase complete
**Size:** Standard

## Problem Statement

digiplot has no visual identity: the README is plain, the .exe and window show a default icon, and the GUI uses only neutral Slint colours. A brand kit (`assets/digiplot-brand-kit.zip`: icon, logos, banner, palette) now exists. Use it for a professional README, the application icon (.exe, window, About) and the GUI colours, without leaving the current native dark look.

## Context & Constraints

- **Current behavior:** README.md is a short text page. The Slint UI (`crates/digiplot/ui/app.slint`, built by `build.rs` via `slint_build::compile`) uses std-widgets and `Palette` for most colours, plus about 20 hardcoded hex values (canvas overlays, markers, selection, borders). No icon is set anywhere. `assets/` is untracked.
- **Pain point:** looks generic; the executable is anonymous in Explorer and the taskbar.
- **Dependencies:** Slint 1.19 `Palette` colour properties are `out` only, so they cannot be overridden from app code; native Fluent widgets keep their colours. The kit palette: surfaces #10242E, #0B1822, #28434F; teal accent #56D9CF; amber points #FFB47B; text #F1F6F5, muted #9CB3BC, axis grey #79949D. Project rules (AGENTS.md): keep LiterArthur-facing behaviour in digiplot-core (untouched here); before done run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- **Tech stack:** Rust 2024 workspace, Slint ~1.19, Windows primary target; icon embedding needs a Windows-only build-dependency (e.g. winresource) in `crates/digiplot/build.rs`.

## Success Metrics

- `assets/brand/` holds the unzipped kit (zip not committed); README.md shows the banner, badges and a full feature tour, and every image link resolves.
- `digiplot.exe` carries `icon.ico` (verified in the built binary resources); the window shows the icon; the About dialog shows the logo.
- In dark scheme the app's own surfaces and accents use the brand palette via a `Brand` Slint global; in light scheme colours are today's. Widgets are unchanged. fmt, clippy `-D warnings` and tests pass; the app launches.

## Architecture & Approach

1. Assets: extract the kit into `assets/brand/`; commit it. Ignore the zip.
2. GUI: add `export global Brand` in app.slint exposing colours that switch on `Palette.color-scheme == ColorScheme.dark` (dark: kit colours; light: existing values). Replace the hardcoded surface/accent colours (e.g. #3a3d41 panels, #c8c8c8 text, point and selection accents) with Brand properties. Keep functional contrast colours (pending/error, brush colours, white overlays) unless they clash.
3. Icon: `build.rs` embeds `assets/brand/icon.ico` on Windows only (no-op elsewhere); `AppWindow` sets `icon: @image-url(...icon.png)`; the About dialog shows a brand logo.
4. README: rewrite with banner, badges (licence, Rust 2024, platform), what it does, build, quick start, using the app, MCP, LiterArthur, workspace layout, licence/Slint attribution. No screenshot. Add a CHANGELOG entry.

## Assumptions & Trade-offs

- Widgets (buttons, line edits, combo boxes) stay native Fluent; only app-drawn surfaces and accents change.
- Light scheme keeps the current look; the brand kit is dark-only.
- Not doing: widget restyling, a different Slint style, a README screenshot, changes to export format or core.

## Open Questions

- Exact choice of build-dependency for the .exe icon (winresource vs embed-resource) is left to implementation; it must not break non-Windows builds.

## Notes

User wants to keep the native dark look and not stray far from the current appearance. Run through `/gps auto` to finish.
