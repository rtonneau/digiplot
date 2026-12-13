# Session: readme-web-demo-link

**Date:** 2026-12-13T14:01:45.695Z
**Status:** Grill phase complete
**Size:** Small

## Problem Statement

The README never links the web version deployed on Vercel, so an interested reader can't try digiplot quickly.

## Context & Constraints

- **Current behavior:** The README links no web demo. The page is deployed by `.github/workflows/web-deploy.yml`.
- **Pain point:** To try digiplot, a reader has to build it.
- **Dependencies:** Production URL https://digiplot-seven.vercel.app/ (given by the user).
- **Tech stack:** Markdown, shields.io badge.

## Success Metrics

- A "Try it in your browser" badge in the README badge row links to the URL.
- A bold line right after the tagline paragraph links to the URL.

## Architecture & Approach

Add the badge (same colours as the others) and one line under the intro paragraph.

## Assumptions & Trade-offs

The URL is stable. No other docs change.

## Open Questions

N/A

## Notes

N/A
