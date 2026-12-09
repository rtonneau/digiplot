# Ticket 02: package-script

**Model:** heavy
**Effort:** high

**Acceptance Criteria:**
- [ ] `scripts/package-windows.ps1` (PowerShell 7, UTF-8) with params `-Untagged`, `-Publish`, `-PublishDir <path>`, `-GitHub`, `-Force`; reads the version with `cargo metadata` (package `digiplot`).
- [ ] Refuses with a clear message and non-zero exit on: dirty git tree; HEAD not tagged `v<version>` without `-Untagged`; `-Untagged` with `-Publish` or `-GitHub`; missing `packaging/release-notes/<version>.txt`; cargo-about not installed (message gives the install command); `-Publish` without `-PublishDir`; `-PublishDir` not an existing folder; an existing same-version ZIP in the publish folder without `-Force`.
- [ ] Builds with `cargo build --release --locked -p digiplot`, stages `dist/digiplot-<version>-windows-x64/` with exactly `digiplot.exe`, `START-HERE.txt`, `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD-PARTY-LICENSES.html`, zips it to `dist/digiplot-<version>-windows-x64.zip` (folder inside the ZIP named like the ZIP), and copies the release notes to `dist/Release notes.txt`. The staging folder is recreated on each run.
- [ ] `-Publish -PublishDir <dir>` moves older `digiplot-*-windows-x64.zip` files in `<dir>` to `<dir>\Older versions\`, then copies the ZIP and `Release notes.txt` into `<dir>`; works with non-ASCII paths (`-LiteralPath`).
- [ ] `-GitHub` checks `gh release view v<version>` exists, then `gh release upload v<version> <zip>`; refuses an existing asset unless `-Force` (then `--clobber`).
- [ ] Prints a short summary: ZIP path, size, version, where it was published.
- [ ] `packaging/START-HERE.txt`: French first, then English: extract the ZIP to a local folder (not run from inside the ZIP or from the Teams/OneDrive folder), double-click `digiplot.exe`, SmartScreen "Informations complémentaires / More info > Exécuter quand même / Run anyway" (unsigned exe), basic workflow (open PNG, calibrate axes, pick points, export CSV), Help > Report a bug, licences in the ZIP.
- [ ] `packaging/release-notes/0.1.0.txt`: bilingual (FR then EN), version 0.1.0, a few lines on what the first release does.
- [ ] `.gitignore` gets `/dist/`.

**Files to Touch:**
- `scripts/package-windows.ps1`
- `packaging/START-HERE.txt`
- `packaging/release-notes/0.1.0.txt`
- `.gitignore`

**Verification Step:**

Run:
```bash
pwsh -NoProfile -File scripts/package-windows.ps1 -Untagged; pwsh -NoProfile -Command "Expand-Archive dist/digiplot-0.1.0-windows-x64.zip -DestinationPath .scratch/tests/2026-12-09__export-publish-digiplot-teams/unzip -Force; Get-ChildItem -Recurse .scratch/tests/2026-12-09__export-publish-digiplot-teams/unzip | Select Name"
```

Expected:
On a clean tree (files committed), the script succeeds and the ZIP holds the five files under `digiplot-0.1.0-windows-x64/`; `dist/Release notes.txt` exists. Refusal cases checked by hand: `-Untagged -Publish`, `-Publish` without `-PublishDir`, a dirty tree, a missing tag without `-Untagged`. Publish checked against a temp folder with an accented name under `.scratch/tests/...` (e.g. `Université test`), including a second run that moves a fake older ZIP to `Older versions\` and the same-version refusal without `-Force`. Do not publish to the real Teams folder or GitHub.

**Notes:**

Never default `-PublishDir` to the user's Teams path. Use `$ErrorActionPreference = 'Stop'` and check `$LASTEXITCODE` after each native command. Use `Compress-Archive` (built in). Use the cargo-about invocation settled in ticket 1. START-HERE and the release notes are user-facing: plain, short sentences; save them UTF-8 (with BOM if Notepad needs it to show accents correctly; check). The `-GitHub` path cannot be exercised end to end (no release yet); verify its refusal when the release does not exist.
