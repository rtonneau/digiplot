# Ticket 02: core-agent-view

**Model:** medium
**Model (Jev):** sonnet-5.5 (confidence 0.42)
**Effort:** medium

**Acceptance Criteria:**
- [ ] `digiplot-core` renders an Agent view: given a Project, its image, a region in image pixels (default: Crop region, else the whole image) and a zoom (or a max output size), it returns an RGBA image of that region scaled with nearest-neighbour, a labelled pixel grid in full-image coordinates (grid step chosen from the zoom), and the Calibration points and Points drawn (reusing the Overlay's drawing where possible).
- [ ] Output size is capped (e.g. 1568 px on the long side) so it fits a vision model; the returned metadata gives the region and scale used.
- [ ] Unit tests: grid labels sit at the right image coordinates, a region outside the image is refused or clamped, marks appear at the scaled positions.

**Files to Touch:**
- `crates/digiplot-core/src/agent_view.rs`
- `crates/digiplot-core/src/overlay.rs`
- `crates/digiplot-core/src/lib.rs`

**Verification Step:**

Run:
```bash
cargo test -p digiplot-core agent_view
```

Expected:
The new agent_view tests pass.

**Notes:**

`overlay.rs` already draws text with font8x8 and marks; factor shared drawing helpers rather than duplicating them. Labels show full-image pixel coordinates so an agent can name a pixel directly.
