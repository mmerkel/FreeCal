# 241: Every stored value is read through `stored`, which Clippy enforces

**What to build:** `conformance.md` item 3 says every stored value is read through one reader (`stored`, `core/src/store/sql/mod.rs`), which stops FreeCal on a value that doesn't read (a Local Store Malfunction, ADR 0021, case 1). Nothing enforces it: rusqlite's `Row::get` is public, and about 55 reads in the core call it directly. The review of 180 found one in new code (`Store::snapshot_uids`), as the review of 239 did before. Make Clippy refuse a direct read, so the pre-commit hook (`cargo clippy --all-targets -- -D warnings`) fails on one.

- **The lint.** `core/clippy.toml` lists `rusqlite::Row::get`, `get_ref`, `get_unwrap` and `get_ref_unwrap` under `disallowed-methods`, each with the reason "read a stored value through `stored`". The one allowed call is in `read_column` (`store/sql/mod.rs`), under `#[expect(clippy::disallowed_methods, reason = …)]`.
- **Three readers, one rule each:**
  - `stored`: every column of a table's row, foreign-key IDs such as `calendar_id` included, and `uid`.
  - A reader of a row's own ID, its `INTEGER PRIMARY KEY` (proposed name `row_id`), read first to name the Stored Row a Malfunction reports. Nothing else goes through it.
  - A reader of a value SQL computes rather than stores: `count(*)`, `min(id)` and other aggregates, `PRAGMA user_version` (proposed name `computed`). A column read straight from a table never goes through it.
- **Every direct read moves** to one of the three, in `store/sql/mod.rs`, `store/sql/mirror/caldav.rs`, `store/schema.rs`, `store/check.rs` and whatever `journal/` 182 leaves. Among them, the Store Check's reader of the current Event Versions reads `calendar_id` and `uid` directly (`store/sql/mod.rs`, near `event_fields`' readers).
- **Test code may read directly:** `#![cfg_attr(test, allow(clippy::disallowed_methods))]` in `core/src/lib.rs`, and an `allow` on the test Harness's readers (`core/tests/support/mod.rs`). The library built without `test` is still checked, as `--all-targets` builds it too.
- **`CODING_STANDARDS.md`**, "Local Store", gains the rule: a stored value is read through `stored`, a row's own ID through the ID reader, a value SQL computes through the computed reader; Clippy refuses any other read. `conformance.md` item 3 says Clippy enforces it.

Spec: "Untrusted content". ADR 0021 (case 1). `CODING_STANDARDS.md`, "Conformance" and "Local Store". Layout: "By phase", P2, 241.

**Blocked by:** 182

**Status:** ready-for-agent

**Effort:** M

- [ ] `core/clippy.toml` disallows rusqlite's `Row::get`, `get_ref`, `get_unwrap`, `get_ref_unwrap`; the only allowed call is in `read_column`
- [ ] A row's own ID and a computed value each have one reader; every direct read outside test code goes through `stored` or one of them
- [ ] Test code may read directly; the library without `test` is checked
- [ ] A direct read added to the library fails the pre-commit hook (checked by hand once, then removed)
- [ ] `CODING_STANDARDS.md` names the three readers; `conformance.md` item 3 says Clippy enforces the rule
- [ ] The Store Check passes; every test that passed before passes

## Comments

- From the review of 180. Strongest con: it's a lint, not a type guarantee. An `#[expect]`, or a stored field read through the ID or computed reader, still gets past it, and the line between a row's own ID and a stored value stays a judgement for review.
- 2026-12-01 (with the user): written `ready-for-agent`. After 182, so `journal/`'s reads aren't moved only to be deleted. Numbered 241, not 240, as 239 and the plan name "the former 240", which was fused into 239.
