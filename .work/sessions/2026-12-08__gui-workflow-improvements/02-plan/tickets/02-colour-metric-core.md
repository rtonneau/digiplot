# Ticket 02: colour-metric-core

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `Dataset` gains optional `metric` (`delta_e` | `rgb`) and `tolerance`; missing fields mean ΔE with default 10; RGB default stays 60.
- [ ] Auto-trace compares in CIELAB ΔE (sRGB → Lab, D65) when the metric is ΔE; a test shows a lighter/darker shade of a hue traced under ΔE that RGB 60 misses, and a different hue not matched.
- [ ] The `auto_trace` Operation and MCP tool accept optional `metric`; `tolerance` is interpreted in the effective metric (explicit param, else Dataset, else ΔE default).
- [ ] Error messages name the metric and its default (no hardcoded "RGB distance ... 60" when ΔE is used).
- [ ] A set-Dataset-trace-settings Operation (metric/tolerance) exists so the GUI and agents store them; switching metric resets tolerance to that metric's default.
- [ ] `docs/mcp.md` documents `metric`, the ΔE scale and the break; the Export is unchanged.

**Files to Touch:**
- `crates/digiplot-core/src/trace.rs`
- `crates/digiplot-core/src/project.rs`
- `crates/digiplot-core/src/ops.rs`
- `crates/digiplot-mcp/src/tools.rs`
- `crates/digiplot-mcp/src/headless.rs`
- `crates/digiplot-mcp/tests/mcp_stdio.rs`
- `docs/mcp.md`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass, including new ΔE trace tests, Operation JSON round trips with `metric`, and `literarthur_import` tests unchanged.

**Notes:**

ADR 0007. Keep the colour conversion in core with no new heavy dependency (a small sRGB→Lab function is enough). Default ΔE tolerance 10 is a starting value; tune in tests if a fixture shows it is too tight.
