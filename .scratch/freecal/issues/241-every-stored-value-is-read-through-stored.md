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

**Status:** done

**Effort:** M

- [x] `core/clippy.toml` disallows rusqlite's `Row::get`, `get_ref`, `get_unwrap`, `get_ref_unwrap`; the only allowed call is in `read_column`
- [x] A row's own ID and a computed value each have one reader; every direct read outside test code goes through `stored` or one of them
- [x] Test code may read directly; the library without `test` is checked
- [x] A direct read added to the library fails the pre-commit hook (checked by hand once, then removed)
- [x] `CODING_STANDARDS.md` names the three readers; `conformance.md` item 3 says Clippy enforces the rule
- [x] The Store Check passes; every test that passed before passes

## Comments

- From the review of 180. Strongest con: it's a lint, not a type guarantee. An `#[expect]`, or a stored field read through the ID or computed reader, still gets past it, and the line between a row's own ID and a stored value stays a judgement for review.
- 2026-12-01 (with the user): written `ready-for-agent`. After 182, so `journal/`'s reads aren't moved only to be deleted. Numbered 241, not 240, as 239 and the plan name "the former 240", which was fused into 239.
- Started from commit 461e1dd.
- 2026-12-02 (implemented, user away). Decisions, for review:
  1. `read_column` (`store/sql/mod.rs`) is now the bare read, returning `rusqlite::Result`, which `stored`, `row_id` and `computed` all go through, so the one `#[expect]` is in it as the ticket says. What it did before, naming the column that doesn't read, is `read_field` (new name), for `stored` and `read_event_fields`. Strongest con: one more small function beside `stored`.
  2. `row_id` reads only `i64`, or `Option<i64>` for a `LEFT JOIN`'s missing row (`has_guests`), through a trait `RowId` (new term): a stored text can't be read through it. Strongest con: a trait existing only to narrow a lint's escape hatch; a stored integer foreign key still type-checks through it, so review still judges it.
  3. `row_id` and `computed` return `rusqlite::Result` rather than stopping FreeCal: neither reads a stored value, so a failure is a bug in the query (a wrong index), not a Local Store Malfunction. Strongest con: the readers differ in how they fail, so a stored value misfiled under `row_id` would fail as an ordinary error, not a Malfunction.
  4. A `min(id)`/`MIN(rowid)` naming the Stored Row (`snapshot_uids`, `undo_uids`, `unsent_uids`) goes through `computed`, as the ticket's list puts aggregates there; `snapshot.id` in `undo_uids`'s join through `row_id`. `server_calendar_states`' `COUNT(*)` of Unsent Changes moved from `stored` to `computed`; the literal `TRUE`/`FALSE` in `known_server_resources` and the Store Check's invariant lines (text the query builds) and `PRAGMA user_version` too. Strongest con: an aggregate's failure is no longer reported naming a row.
  5. The Store Check's `current_event_versions_by_uid` reads the row ID first and `calendar_id` and `uid` through `stored`: one that doesn't read stops FreeCal with a Malfunction line rather than failing the check with an error. Strongest con: the Store Check reports every other unreadable field as a violation; these two now panic. `event_version` is `STRICT` (178), so it can't happen short of a schema change.
  6. The Harness's three readers (`arrange_local_store`, `event_row`, `read_local_store`) each carry an `allow`, not the whole `tests/support/mod.rs`, per the ticket; no other integration test reads directly.
- New terms: `RowId` (trait, `store/sql/mod.rs`), what `row_id` reads; `read_field`, the reader naming the column that doesn't read; `row_id` and `computed` as the ticket proposed them.
- Checked by hand: `row.get(3)` planted in `known_server_resources` failed `cargo clippy --all-targets -- -D warnings` from the repo root, then removed.
- Conformance Breaches: none added or ended; item 3 now says Clippy enforces its one reader.
- 2026-12-02 (with the user, after implementing): a wrapper beats the lint long-term, so 244 and 245 put every read and write behind the Local Store Connection, after 196. Decision 3 is reversed there: a failure in any of the three readers is a Local Store Malfunction and stops FreeCal. Decision 4's rule tightens there: computed values only from row IDs and constants, through named methods. 243 makes `account`, `calendar` and `app_state` `STRICT`.
- 2026-12-02: Review of 461e1dd..b6361b0.
  - Fixed: the Malfunction line of an Event Version's UID that doesn't read left out its Calendar (ADR 0021, case 1) in `current_event_versions_by_uid`, `snapshot_uids` and `undo_uids` (`store/sql/mod.rs`). They and `event_row` now read both through `calendar_and_uid`, the Calendar first; the reader of the later Snapshots of a UID names the Calendar it is given. Test: `every_reader_of_an_event_versions_uid_names_its_calendar`. Strongest con: 244 replaces the helper.
  - Fixed: `CODING_STANDARDS.md`, `core/clippy.toml` and three comments in `store/sql/mod.rs` said every column goes through one of three readers; an Event's fields go through `read_event_fields`, which returns the field that doesn't read. They name it now.
  - Fixed: `CODING_STANDARDS.md` and `conformance.md` item 3 said Clippy refuses every other read. rusqlite's `TryFrom<&Row>` for tuples (`row.try_into()`) reads columns past the lint, and no `disallowed-methods` entry can name that one impl; nothing uses it. Both, and `core/clippy.toml`, now say what is left to review until 244, which hands out no `Row`. Strongest con: the gap stays open until then.
  - Fixed: the doc of `current_event_versions_by_uid` said one that doesn't read is left out; a Calendar or UID that doesn't read stops FreeCal. `row_id`'s doc and `CODING_STANDARDS.md` said it is only read to name the Stored Row; `undo_uids` and `account_calendars` return it.
  - Fixed: a test's comment said an Event's UID, in a `STRICT` table, always reads. `STRICT` takes text that isn't UTF-8, which doesn't.
  - Fixed: 244 had no box for the two terms it adds to `GLOSSARY.md`, nor for taking out what is left to review until it.
  - Declined: `read_column` and `read_field` differ only in their error and are named alike. Strongest con: a reader has to look up which is which; but both are private to one file and 244 replaces them.
  - Declined: the same `allow` three times in the Harness (decision 6): one on the whole of `tests/support/mod.rs` would allow more than the ticket does. Strongest con: the repetition.
  - Decision, for review: decision 5's reason was wrong. `event_version` is `STRICT`, but a UID that isn't UTF-8 can be written into it by hand, and the Store Check then stops on it instead of reporting it with the other violations (ADR 0018, "Where the invariants are recorded"). Left as decided. Strongest con: the stop hides every other violation, as the review of 238 found for two Event Versions of one Occurrence, which is reported since. Before 241 it ended the Store Check with an error, so nothing was reported then either.
  - New terms: `calendar_and_uid` (new term), the reader of a row's Calendar and UID together.
  - Conformance Breaches: none added or ended; item 3 says what Clippy leaves to review.
- 2026-12-02 (with the user, after the review): decisions 1, 2, 5 and 6 approved. For 5: FreeCal only writes UTF-8, so a UID that isn't comes only from a test or a Local Store file changed or damaged outside FreeCal, and the Store Check may stop on it.
- 2026-12-02: correction to the review: the reads left to review (`TryFrom<&Row>`, a column under the wrong reader) end in 245, not 244, as the Store Check, the migrations and the Calendar History's SQL still reach a `Row` until then. The documents and the box say 245 now.
- 2026-12-02 (with the user): the terms `row_id`, `RowId`, `computed`, `read_field`, `read_column`, `calendar_and_uid` and Stored Row approved as they are; not added to `GLOSSARY.md`.
