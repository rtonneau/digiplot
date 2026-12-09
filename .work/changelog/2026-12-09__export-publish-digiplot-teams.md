---
bump: minor
floor: minor
---
- Windows release package: `scripts/package-windows.ps1` builds `digiplot-<version>-windows-x64.zip` (the exe, a French/English START-HERE.txt and the licence notices) with a `Release notes.txt`, and can publish them to a shared folder such as Teams and to the GitHub Release.
- `digiplot.exe` now links the C runtime statically, so it runs on Windows PCs without the Visual C++ redistributable.
- Licence files `LICENSE-MIT` and `LICENSE-APACHE`, and a generated `THIRD-PARTY-LICENSES.html` listing the licences of every bundled component.
