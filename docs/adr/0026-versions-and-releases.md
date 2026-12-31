# Releases are tags on main, a patch release changes no schema, and only the newest version is maintained

Decided with the user on 2026-12-31. The first functioning version is 0.1.0. After it, a bug fix makes 0.1.1, 0.1.2 and so on, and new features make 0.2.0. No version has a suffix such as `-beta` or `-rc`: 0.x already says that FreeCal isn't finished. What 1.0.0 requires is open.

**All work happens on `main`, and a release is the tag `vX.Y.Z`.** A fix is made on `main` first. Where `main` can be released, the patch release is tagged there. Only where it can't, such as in the middle of a feature, a branch `release/0.1` is made from the last tag and the fix is taken over with `git cherry-pick -x`, which notes the original commit. Once 0.2.0 is out, 0.1 gets no more fixes.

**A patch release changes no schema.** A Local Store counts the migrations it has run, and those of a release are fixed (ADR 0008). A migration on `release/0.1` would take the number of a different one already on `main`, and an upgrade to 0.2.0 would skip that one without an error. It also means that a user can go back from 0.1.2 to 0.1.1, as neither refuses the other's Local Store. A fix that needs a migration waits for the next minor version.

**The version is written in one place**, or a check makes sure that `package.json`, `Cargo.toml` and `src-tauri/tauri.conf.json` agree. The ticket that builds it chooses.

## Considered Options

- **A release branch for every version, from its tag on**: `main` never has to be releasable, but every fix is made twice, also where nothing on `main` stands in the way.
- **Pre-releases (`0.1.0-beta.1`)**: they mark a version that isn't ready for everyone, but 0.x says so already, and FreeCal has no users yet who need the difference.
- **Maintaining the previous minor version**: a user can stay on 0.1 and still get fixes, but every fix has to be carried to code that has moved on.

## Consequences

- A bug whose fix needs a schema change stays in 0.1 until 0.2.0, or is worked around in code.
- A patch release tagged on `main` includes everything on `main`. If that holds a new feature or a migration, the fix goes through the release branch.
- A user of 0.1 who meets a bug after 0.2.0 has to upgrade.
