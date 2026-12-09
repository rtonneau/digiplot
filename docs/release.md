# Releasing digiplot to colleagues

Colleagues get digiplot as a **Package**: `digiplot-<version>-windows-x64.zip`, published with a
`Release notes.txt` in the lab's Teams folder (ADR 0010: a portable ZIP, a static C runtime and
an unsigned exe). `scripts/package-windows.ps1` builds and publishes it.

## What the Package holds

| File | Content |
|---|---|
| `digiplot-<version>-windows-x64.zip` | One folder `digiplot-<version>-windows-x64/` with `digiplot.exe`, `START-HERE.txt` (French, then English), `LICENSE-MIT`, `LICENSE-APACHE` and `THIRD-PARTY-LICENSES.html` |
| `Release notes.txt` | The version and a few lines on what changed (French, then English), copied from `packaging/release-notes/<version>.txt` |

## One-time setup

- PowerShell 7 (`pwsh`) and the MSVC Rust toolchain.
- cargo-about, which generates `THIRD-PARTY-LICENSES.html`:
  `cargo install cargo-about --locked --features cli` (the `cli` feature is required).
- For `-GitHub`: the GitHub CLI (`gh`), logged in.

## Checklist

1. **Write the release notes**: `packaging/release-notes/<version>.txt`, a few lines in French
   then in English, saved as UTF-8. Commit it on `main` before the release; the script refuses a
   version without one.
2. **Cut the release** from an up-to-date, clean `main`: `/gps release` (for the first release,
   `--version 0.1.0`). It merges the changelog fragments into `CHANGELOG.md`, bumps the version
   and tags `v<version>`; its push step pushes the commit and the tag and creates the GitHub
   Release (needed for `-GitHub`).
3. **Pilot build** (first release, or after a change to the build): on 64-bit Windows,
   `pwsh scripts/package-windows.ps1 -Untagged`. Copy only `target\release\digiplot.exe` to a
   colleague's Windows PC and test there: open a PNG, calibrate its axes, export a CSV. This
   checks that the exe runs on their setup and that the basic workflow works. A pilot build
   cannot be published.
4. **Publish** from the tag (`git checkout v<version>`, clean tree):

   ```
   pwsh scripts/package-windows.ps1 -Publish -PublishDir "D:\Université de Namur\LARN-UR - digiplot - Extract data from plots" -GitHub
   ```

   The folder above is the synced Teams folder on one PC: give the one on yours. Older
   `digiplot-*-windows-x64.zip` files there move to `Older versions\`.
5. **Tell colleagues**: download the ZIP from Teams, extract it to a local folder and
   double-click `digiplot.exe` (START-HERE.txt says the same, plus the SmartScreen step).
6. Go back to `main` (`git checkout main`).

## Script reference

`pwsh scripts/package-windows.ps1 [-Untagged] [-Publish -PublishDir <folder>] [-GitHub] [-Force]`

| Flag | Effect |
|---|---|
| (none) | Builds `dist/digiplot-<version>-windows-x64.zip` and `dist/Release notes.txt` from the commit tagged `v<version>` |
| `-Untagged` | Pilot build from an untagged commit; not combinable with `-Publish` or `-GitHub` |
| `-Publish -PublishDir <folder>` | Copies the ZIP and `Release notes.txt` into `<folder>`, after moving older ZIPs there to `Older versions\`. There is no default folder |
| `-GitHub` | Uploads the ZIP to the existing GitHub Release `v<version>` |
| `-Force` | Replaces a ZIP of the same version already in `<folder>` or on the GitHub Release |

The version is the `digiplot` package's version (`cargo metadata`). The script builds with
`cargo build --release --locked -p digiplot` and stops with an `Error:` line, before building,
when the tree has uncommitted changes, HEAD is not tagged `v<version>` (without `-Untagged`),
`packaging/release-notes/<version>.txt` is missing, cargo-about is not installed, or the publish
folder or GitHub Release is missing.

## Notes

- **Static C runtime**: `.cargo/config.toml` links the C runtime statically on
  `x86_64-pc-windows-msvc`, so the exe needs no Visual C++ redistributable.
- **SmartScreen**: the exe is not signed, so its first start from a downloaded ZIP shows
  "Windows protected your PC": **More info**, then **Run anyway**. START-HERE.txt explains it.
- **Licences**: `about.toml` lists the licences accepted from the dependency tree; a new
  dependency under another licence makes the script stop. Slint is used under its Royalty-free
  licence (ADR 0001); its text is in `about.hbs`, because cargo-about 0.9.3 drops the text of
  `LicenseRef-*` licences. On a Slint upgrade, compare the crate's
  `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` with the copy in `about.hbs`.
- **An installer** becomes worth it once colleagues need Start menu shortcuts, `.digiplot` file
  associations, or IT-managed deployment.
