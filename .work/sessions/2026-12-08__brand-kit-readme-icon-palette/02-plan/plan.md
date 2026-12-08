# Implementation Plan

**Session:** brand-kit readme icon palette
**Date:** 2026-12-08T21:39:03.536Z
**Estimated effort:** 3 hours

## Strategy

Land the brand assets first (README and the other tickets depend on them), then the application icon, then the GUI palette, the largest and riskiest change. Each ticket leaves fmt, clippy and tests green.

## Tickets Overview

- **Ticket 1:** Unzip the brand kit into `assets/brand/` and rewrite README.md (banner, badges, feature tour) with a CHANGELOG entry.
- **Ticket 2:** Embed `icon.ico` in digiplot.exe (Windows-only build step), set the window icon, show the logo in About.
- **Ticket 3:** Add a `Brand` colour global to app.slint and apply it on app-drawn surfaces and accents in dark scheme; light scheme unchanged.

## Sequencing Rationale

Assets are shared by all three. The icon is small and isolated. The palette touches many lines of app.slint, so it goes last on a stable base.

## Risks & Mitigation

- **Risk:** the Windows resource crate breaks non-Windows or CI builds → **Mitigation:** gate it with `#[cfg(windows)]`/target check in build.rs and a target-specific build-dependency.
- **Risk:** palette recolouring clashes with native Fluent widgets → **Mitigation:** only app-drawn surfaces and accents change, surfaces stay close to current greys; check by launching the app.
- **Risk:** README links to files that do not exist → **Mitigation:** verify every relative path in the ticket's check.

## Assumptions

- The kit zip content is as listed (icon.ico/png/svg, icon-512.png, logo-*.svg/png, banner.svg/png).
- `assets/` is untracked and may be committed under `assets/brand/`; the zip itself is not committed.
