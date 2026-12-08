# Ticket 03: gui-palette

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `app.slint` exports a `Brand` global with colour properties (surface, surface-alt, border, accent teal #56D9CF, point amber #FFB47B, text, text-muted) that return the kit colours when `Palette.color-scheme == ColorScheme.dark` and today's colours otherwise.
- [ ] App-drawn surfaces and accents (canvas backdrop #3a3d41, muted text #c8c8c8, active tab/selection, point and calibration accents, dataset highlights as fitting) use Brand instead of hardcoded hex; functional colours (pending/error red, brush colours, white translucent overlays, black dimming) are kept unless they clash.
- [ ] Native widgets are untouched; the result stays close to the current dark look.
- [ ] fmt, clippy `-D warnings` and tests pass and the app launches (smoke run).

**Files to Touch:**
- `crates/digiplot/ui/app.slint`
- `CHANGELOG.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && grep -c "Brand\." crates/digiplot/ui/app.slint
```

Expected:
All checks pass and a count well above 0; app starts (run `cargo run -p digiplot` briefly and close, or report if the window cannot be shown).

**Notes:**

Palette in `assets/brand/banner.svg`/icon.svg: navy #10242E / #0B1822, border #28434F, teal #56D9CF, amber #FFB47B, text #F1F6F5, muted #9CB3BC, axis grey #79949D. Slint widgets cannot be recoloured via Palette. Read the whole component list of app.slint before replacing so contrast with native Fluent dark widgets (about #2b2b2b-ish) stays good; do not go far from the present look. Keep the 20 existing hex sites' semantic roles (see grep of `#[0-9a-f]{6}`).
