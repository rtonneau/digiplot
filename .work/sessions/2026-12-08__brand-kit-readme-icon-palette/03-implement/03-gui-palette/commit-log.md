# Ticket 03: gui-palette

**Status:** ✅ Done

## Local Test Result

fmt --check, clippy -D warnings, cargo test all pass; `grep -c 'Brand\.' app.slint` = 35. Smoke run: digiplot.exe started, stayed up, window and exe icons visible in a screenshot.

## Review Notes

Base 4324431. Added `global Brand` (dark: #0b1822 bg, #10242e panels/bars, #28434f borders, #56d9cf accent/selection/rubber band, #ffb47b selected point/crop outline/pending cross, #0b1822 canvas, #9cb3bc canvas text; light: the former colours). Replaced Palette background/alternate-background/border/selection/accent uses and the hardcoded canvas, loupe, highlight and rubber-band hex. Kept functional colours (error red, magenta cross, brush colours, white overlays). Not verified visually: the OS is in light scheme here, so the dark palette was not seen on screen; light scheme was seen and is unchanged.

## Blockers / Challenges

None.

## Commits

- 9922465 feat: brand colour palette for the app's own surfaces and accents (ticket 03)

## Time Spent

2m (ticket-start.js to ticket-complete.js)
