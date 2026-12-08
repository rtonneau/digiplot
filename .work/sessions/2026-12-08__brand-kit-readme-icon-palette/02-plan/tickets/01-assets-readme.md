# Ticket 01: assets-readme

**Model:** medium
**Effort:** medium

**Acceptance Criteria:**
- [ ] `assets/brand/` contains the 10 kit files, extracted from `assets/digiplot-brand-kit.zip`; the zip is listed in `.gitignore`.
- [ ] README.md starts with the banner, has badges (licence, Rust edition 2024, platform Windows), a feature tour, Build, Quick start, Using the app, MCP, LiterArthur, Workspace layout and Licence sections, keeping all existing facts accurate (read `docs/mcp.md` and the code rather than inventing).
- [ ] Every relative link and image in README.md resolves to an existing file.
- [ ] CHANGELOG.md has an entry for the brand kit/README.

**Files to Touch:**
- `assets/brand/*`
- `.gitignore`
- `README.md`
- `CHANGELOG.md`

**Verification Step:**

Run:
```bash
ls assets/brand | wc -l && grep -oE '\]\(([^)#]+)' README.md | sed 's/](//' | grep -v '^http' | while read p; do [ -e "$p" ] || echo "MISSING $p"; done; grep -o 'assets/brand/[a-z0-9.-]*' README.md | sort -u
```

Expected:
10, no `MISSING` lines, and the banner path listed.

**Notes:**

Keep the user's tone and the existing statements; the README is English. Link `../../AICODE/LiterArthur` as today. Read the CHANGELOG format first and follow it. HTML `<img>`/`<picture>` is fine for the banner (centred, with logo-light/dark `<picture>` optional).
