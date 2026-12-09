# Ticket 01: reopen-tabs-setting

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `Settings` gains `reopen_tabs: bool`, default `false`; a settings file without it (old file) loads with `false`; it round-trips through save/load.
- [ ] A pure helper (e.g. `Settings::tabs_to_reopen(&self) -> (Vec<PathBuf>, Option<PathBuf>)` in settings.rs) returns the saved tabs and active tab when `reopen_tabs` is on and nothing when off; `Ctx::start_tabs` uses it, so with the setting off `tabs::restore(&[], None, …)` gives one empty Start page tab and no "Reopened … tab(s)" message.
- [ ] Open tabs keep being tracked in `settings.open_tabs` / `active_tab` whatever the setting: `persist_tabs` / `set_open_tabs` are not conditioned on `reopen_tabs`, and a test shows `set_open_tabs` still records tabs with `reopen_tabs` false.
- [ ] File ▸ Settings shows a "Reopen last tabs at start" checkbox bound to the setting; changing it saves the settings.
- [ ] Quitting with open Drafts still asks Save / Keep / Discard (code path unchanged); kept Drafts stay in Recent Projects.
- [ ] Unit tests (named with the prefix `reopen_`) cover the default, old-file load, round trip, the helper on/off and tracking while off.

**Files to Touch:**
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/ui/app.slint`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -p digiplot
```

Expected:
fmt and clippy clean; all digiplot tests pass, including the new `reopen_` tests.

**Notes:**

Start code: `Ctx::start_tabs` in main.rs calls `tabs::restore(&folders, active, drafts)`; `persist_tabs` keeps the Settings in step and must keep doing so. Update `defaults_match_todays_behaviour` and `json_round_trip` tests for the new field. The Settings dialog is the flat overlay in app.slint around "Default Project folder"; follow how `settings-loupe-always` is wired (property + callback + `set_default_*` in main.rs).
