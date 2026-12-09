# Colleagues get a portable ZIP on Teams, static CRT, unsigned

_ADR 0010, recorded 2026-12-09 (session 2026-12-09__export-publish-digiplot-teams)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

Lab colleagues get digiplot as a versioned ZIP (`digiplot-<version>-windows-x64.zip`: the exe, a bilingual START-HERE.txt and the licence notices) in a Teams folder, built by `scripts/package-windows.ps1`. There is no installer until Start menu shortcuts, `.digiplot` file associations or IT-managed deployment are needed. The exe links the C runtime statically (`+crt-static`) so it runs without the VC++ redistributable, and it is not code-signed, so the first launch shows SmartScreen's "Run anyway", which START-HERE explains.
