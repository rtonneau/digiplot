# Ticket 03: web-eyedropper

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] The binding exposes calls to arm and cancel the Eyedropper and to ask whether it is armed. While armed, a left click on the image sets the active Dataset colour to that pixel (one undo step) and disarms it. A click off the image keeps it armed and sets the same status error as the desktop ("Click on the image to read a colour. Esc cancels the eyedropper.").
- [ ] While armed, a click adds no Point and places no Calibration cross. Esc disarms it.
- [ ] The web Datasets panel has an "Eyedropper" button next to the colour field. While armed, it reads "Cancel pick" and is highlighted. It is disabled without an active Dataset.
- [ ] The refusal text "give the Dataset a colour (Eyedropper)" from ticket 1 matches a button the user can now see.
- [ ] A node binding test and a Playwright e2e cover the flow: arm, click a coloured pixel, the Dataset colour changes, undo restores it.

**Files to Touch:**
- `crates/digiplot-wasm/src/lib.rs`
- `crates/digiplot-wasm/tests-node/binding.test.mjs`
- `web/src/wasm.ts`
- `web/src/datasets.ts`
- `web/src/canvas.ts`
- `web/src/shortcuts.ts`
- `web/e2e/calibrate-and-pick.spec.ts`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && bash scripts/build-wasm.sh && (cd crates/digiplot-wasm/tests-node && node --test) && (cd web && npm test && npx playwright test)
```

Expected:
Every check is clean and passes, including the new Eyedropper binding test and e2e spec.

**Notes:**

- Reuse core's pixel lookup: the desktop uses `state::pixel_at` and `set_colour` (`crates/digiplot/src/main.rs` `sample_colour`, around line 1691). Check whether `pixel_at` lives in digiplot-core; if not, move it there so both front ends share it.
- The binding's press handler must check the armed flag before `Drag::press`, as the desktop's `drag_start` does.
- Esc is already listed in the shortcuts ("Cancel a drag, the eyedropper or a Crop…"). Wire it to cancel the web Eyedropper.
