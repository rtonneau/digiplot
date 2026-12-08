# Ticket 01: layout-metadata-toolbar

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: exit 0, all suites pass (75, 194, 17, 4 tests plus 1 ignored doc). Output: `.scratch/tests/2026-12-08__gui-workflow-improvements/evidence/t01.txt`. Settings tests extended: default (hidden), JSON round trip, old file without the field loads hidden.

## Review Notes

Base commit: 1b6fe5d8029c62a8273503c47f539fdfcad7e5bb. Review rounds: 0.

- Metadata hidden by default: `Settings.show_metadata` (serde default false); GroupBox is `if root.show-metadata`; View > Metadata menu item (check mark in title) calls `set-show-metadata`, saved via `App::set_show_metadata`.
- Toolbar: new 30px row under the menu bar with Off/2x/4x/8x buttons and an "always on" checkbox, wired to existing `loupe-set-factor` / `loupe-set-always`.
- Loupe group removed from the side panel.
- Not checked visually (no GUI run); Slint compiled via cargo build.

## Blockers / Challenges

None

## Commits

- 9bbdde8 feat: hide Metadata behind View menu, Loupe toolbar (ticket 01)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
