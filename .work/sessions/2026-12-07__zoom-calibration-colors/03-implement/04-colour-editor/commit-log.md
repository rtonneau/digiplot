# Ticket 04: colour-editor

**Status:** ✅ Done

## Local Test Result

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`: all pass (digiplot 41 tests, core 82, doc 1 + 1 ignored). New tests: hex parse (hash/case/trim), hex refusals, hex format and round trip, 16 distinct presets, pixel lookup in image coordinates. Output kept in `.scratch/tests/2026-12-07__zoom-calibration-colors/evidence/04-cargo-test.txt`. `cargo run` not exercised (no GUI access).

## Review Notes

Parent: base a10e467e1a69299ec0c34a2c02fe320bddb00ea6; pre-existing changes: only gps session state under .work/ (parent-owned).

- Panel (app.slint, Datasets group): current-colour swatch, `#rrggbb` field, Eyedropper button, 16 preset swatches (8 per row), up to 8 Image colours (cached list from ticket 03).
- Swatch, Image colour and valid hex all go through `App::set_colour` -> `Project::set_dataset_colour` via `History::edit` (undoable); canvas and Dataset list read `colour_of` on every push. An invalid hex sets the error status, leaves the colour and re-shows the current hex; an unchanged valid hex is a no-op.
- Eyedropper: `App.eyedropper` flag, the mode is untouched (so the click "returns" to it). Next left press on the canvas (not Space-pan) reads the pixel with `state::pixel_at` (full-image coordinates) and disarms; a click off the image keeps it armed with an error. Esc, a mode change or loading a Project cancels it; pressing the button again also cancels. The hint under the canvas shows the eyedropper text while armed.
- Hex and pixel logic are in `state.rs` (`parse_hex`, `format_hex`, `pixel_at`, `PRESET_COLOURS`) with unit tests.
- Not checked: the visual layout and clicks (no GUI access); Esc only reaches the canvas when it has focus (buttons hand focus back to it).

Parent: no independent reviewer, because the change is UI-only in the app crate and core is untouched. The parent read the eyedropper path. drag_start consumes the armed left click and leaves Drag::None, so release yields Action::None and no Point is added. Colour changes go through set_dataset_colour, which is undoable. The parent re-ran fmt && clippy && test: exit 0 (evidence/ticket04-verify-parent.txt). Accepted. The GUI was not exercised by hand. Known limit: Esc cancels the eyedropper only while the canvas has focus.

## Blockers / Challenges

None

## Commits

- 7dffff3 feat(ui): dataset colour editor with presets, hex, image colours and eyedropper (ticket 04)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
