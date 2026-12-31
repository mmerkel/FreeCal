# 335: One source for the version

**What to build:** FreeCal's version is written in one place, so that a release can't name two (ADR 0026, which leaves the choice between one place and a check to this ticket).

- **One place:** the root `Cargo.toml` (`[workspace.package]`), which the core and the shell take already. `src-tauri/tauri.conf.json` names no version, as Tauri then takes the shell crate's. `package.json` is private and never published: its `version` goes, if npm and the build work without it, else the pre-commit hook compares it. Strongest con: Tauri's fallback is implied by a missing line, so a comment in the root `Cargo.toml` says it.
- **Where it shows:** About, the `.deb` and what FreeCal sends as its name to a server all give this version.
- **0.1.0 is set** by this ticket if it isn't yet.
- **A release's steps** are written down in `docs/` for whoever tags it: set the version, commit, run the checks, build the `.deb` (28), tag `vX.Y.Z` on `main` (ADR 0026).

ADR 0026.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] The version is written in one place, or a check in the pre-commit hook refuses a difference
- [ ] About and the built package show it
- [ ] The steps of a release are written down
- [ ] ADR 0026 names the choice

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
