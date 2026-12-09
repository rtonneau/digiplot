# Ticket 02: package-script

**Status:** ✅ Done

## Local Test Result

Run on a clean tree (temporary commit da4d1e0, undone afterwards with `git reset --soft HEAD~1`; temporary local tags deleted, nothing pushed):
- `package-windows.ps1 -Untagged`: `Packaged digiplot 0.1.0: ...\dist\digiplot-0.1.0-windows-x64.zip (9,2 MB)`, `Release notes.txt` next to it, "Pilot build from da4d1e0 ... not for publishing". Expand-Archive: `digiplot-0.1.0-windows-x64/` with digiplot.exe, LICENSE-APACHE, LICENSE-MIT, START-HERE.txt, THIRD-PARTY-LICENSES.html (exactly five). The cargo-about Slint warnings are filtered out.
- The extracted digiplot.exe starts (window "digiplot" alive after 4 s), then was closed.
- Refusals (exit 1, clear message): dirty tree (lists the files); no tag without -Untagged ("HEAD is not tagged v0.1.0 ..."); `-Untagged -Publish`; `-Publish` without `-PublishDir`; `-PublishDir nope` (missing folder); a second `-Publish` of the same version ("... already exists. Pass -Force"); `-GitHub` with no Release v0.1.0 ("There is no GitHub Release v0.1.0 ...").
- With a temporary local tag v0.1.0: `-Publish -PublishDir ".scratch/.../02-Université test"` holding a fake `digiplot-0.0.9-windows-x64.zip`: the old ZIP moved to `Older versions\`, the new ZIP and `Release notes.txt` copied; the accented path works. `-Force` republishes the same version.
- Not exercised end to end: a real `gh release upload` (no release exists yet) and the real Teams folder, as the plan says.

## Review Notes

Base: 30598da1a6a6815b2982b3824e1d0aae2a275cda; pre-existing changes: only the session's .work files. Inline mode.

Criteria met. Choices: the success and error lines use plain ASCII ("Error:", "Packaged", "Published") instead of emoji, which showed as "?" in some consoles. `-PublishDir` without `-Publish` is refused too. The cargo-about call adds `--locked --target x86_64-pc-windows-msvc -c about.toml` (ticket 01). START-HERE and the release notes are UTF-8 with BOM (Notepad shows the accents); the menu names in START-HERE match app.slint (File > Open image…, Export panel > Export to…, Help > Shortcuts / Report a bug). Inline assessment, no independent reviewer: Ticket review is `risk`, there is no security, migration or public API change, and the verification ran.

## Blockers / Challenges

- The dirty-tree check also counts the session's own .work changes, so the verification needed a temporary commit; releases run from a clean main, so this does not affect real use.
- `gh release upload` cannot be tested until v0.1.0 is pushed and released; only its refusal path was checked.

## Commits

- cc72f0e feat: Windows Package script, START-HERE and 0.1.0 release notes (ticket 02)

## Time Spent

3m (ticket-start.js to ticket-complete.js)
