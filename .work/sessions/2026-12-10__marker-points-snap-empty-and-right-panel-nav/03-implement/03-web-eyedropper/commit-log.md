# Ticket 03: web-eyedropper

**Status:** ✅ Done

## Local Test Result

Ran the Verification Step command (cargo fmt --check, clippy -D warnings, cargo test, build-wasm.sh, node --test in tests-node, web npm test, npx playwright test). Results: fmt and clippy clean; cargo test ok; node tests 24/24 pass (new Eyedropper test); Vitest 25/25; Playwright 68 passed, 2 skipped (new Eyedropper e2e passes in chromium, firefox, webkit). The first Playwright run failed only on my own test's fixture assumption (see Blockers).

## Review Notes

The binding already had armEyedropper, the armed-press check before Drag::press, Esc handling and core's pixel_at (no move needed). Added cancelEyedropper() and eyedropperArmed() to digiplot-wasm; the Datasets panel gets an Eyedropper button (Cancel pick and highlighted while armed, disabled without an active Dataset); canvas.ts no longer starts a Zone shape drag while armed. Esc already flows through handleKey to the binding, so shortcuts.ts needed no change. Off-image click error text matches the desktop. The ticket-1 refusal text names a visible button. No review rounds yet.

## Blockers / Challenges

The e2e's first version clicked a pixel whose colour equalled the Dataset's default colour (#c81e1e) and a point position that was white; fixed by setting #00ff00 first and clicking the known curve pixel (124, 123).

## Commits

- 72e5b42 feat(web): Eyedropper in the Datasets panel (ticket 03)

## Time Spent

5m (ticket-start.js to ticket-complete.js)
