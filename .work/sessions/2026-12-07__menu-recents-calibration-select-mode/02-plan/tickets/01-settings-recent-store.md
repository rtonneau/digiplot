# Ticket 01: settings-recent-store

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `crates/digiplot/src/settings.rs` defines a serde `Settings` (loupe factor, loupe always, default Project folder `Option<PathBuf>`, marker size S/M/L, recent `Vec<PathBuf>`) with defaults equal to today's behaviour (Loupe factor default, Always show off, M size, no folder, empty list).
- [ ] Pure functions: push a recent folder (moves it to the front, no duplicates by normalised path, capped at 10) and remove a folder.
- [ ] Load/save `settings.json` in the per-user config dir (`%LOCALAPPDATA%\digiplot`, i.e. AppData\Local\digiplot, on Windows; every persisted app state goes there). Loading a missing file, garbage or unknown fields gives defaults and never panics. Saving creates the directory.
- [ ] At startup the app loads Settings and applies the Loupe factor and Always show. Every successful Project open or create pushes its folder and saves.
- [ ] Unit tests: push order, dedupe, cap at 10, remove, JSON round trip, garbage → defaults (tempfile dir).

**Files to Touch:**
- `crates/digiplot/src/settings.rs`
- `crates/digiplot/src/main.rs`
- `crates/digiplot/Cargo.toml`

**Verification Step:**

Run:
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Expected:
All pass, including the new `settings` tests.

**Notes:**

The load and save path functions take the config dir as a parameter so tests can use a temp dir. `main` resolves the real one. Add `tempfile` as a dev-dependency of `digiplot` if needed. Keep this out of `digiplot-core`: it is not LiterArthur-facing (AGENTS.md).
