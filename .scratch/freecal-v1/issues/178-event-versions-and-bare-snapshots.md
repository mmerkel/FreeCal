# 178: Event Versions are rows that never change; `event` becomes a view

**What to build:** The first part of the Calendar History (ADR 0018, "Event Versions"): a write to an Event inserts a new Event Version instead of changing a row, and each Event Version begins and ends with a Snapshot. Old ticket 145 (`git show design/snapshot-line:.scratch/freecal-v1/issues/145-event-versions-table.md`), with `begin` and `end` brought forward from old 146, so there is no user's Current-Version Mark column. The Change Journal keeps recording and undo stays per Event until 182.

- **`core/src/history/`** with the Snapshot Writer (`SnapshotWriter`, `history/mod.rs`, SQL in `history/versions.rs`, `pub(super)`): it opens with the Database Transaction, writes the `snapshot` row with its first change and none for a step that changes nothing, and has `put`, `remove` and the reads the edits need. Every write (create, edit, delete, reschedule, the scope edits, Propagate, import, the Change Journal's undo) goes through it: the `JournalTransaction` calls it for its row writes.
- **Tables:** `snapshot` bare (`id`, the line's order, and `made_at`; origin is 179's); `event_version` with what `event` holds today, `begin` → `snapshot` `ON DELETE SET NULL`, `end` → `snapshot` `ON DELETE CASCADE`; the partial unique index on (Calendar, UID, recurrence ID) where `end IS NULL`, today's rule of one Recurring Event or single Event per Calendar and UID kept among those rows; a partial index on (Calendar, start) where `end IS NULL`. `event` is a view over the rows where `end IS NULL`; the readers in `store/sql/mod.rs` read it unchanged. Each constraint carries a comment naming its rule and ADR. The schema changes in place (no real Local Store).
- **A write** inserts the new row, even when its content equals an earlier row's (no lookup), and sets `end` on the row it replaces. Old rows stay; nothing is dropped until 185.
- **Row IDs:** `EventId` becomes the Event Version's row ID and changes with every write; callers in `event/` reload by key. **Glue until 182, named:** the Change Journal, undo per Event and the Sent Event Rows identify an Event by a never-reused ID (ticket 85). A column carries that ID from each row to its successor, and the view shows it where they read it, so they work unchanged; 182 removes it with the Change Journal. Trade-off: a column that lives four tickets, against rewriting the identity inside code that goes.
- **Conformance** (`CODING_STANDARDS.md`, "Conformance"): `snapshot` and `event_version` are `STRICT` tables, so a value of the wrong type is refused when written, not skipped when read; `event_version`'s flags (`all_day`, `zone_pinned`, `description_html`) carry `CHECK (… IN (0, 1))`. What SQL can't check (times, zones, rules, recurrence IDs read) is 216's Store Check.
- The update triggers on `event_version` and the Store Check are 179's.
- No change to the core interface or to what the user sees.

Spec: "Local Store"; "Calendar History". ADR 0018 ("Event Versions", "Snapshots", "Who may write"). Layout: "New terms" (Snapshot Writer); "Interfaces designed twice", "The store of Event Versions"; "Tables (end state)" (`snapshot`, `event_version`, `event`); "By phase", P2, 178.

**Blocked by:** 174

**Status:** done

**Effort:** M

- [x] `history/` with `SnapshotWriter`; nothing outside `history` writes `event_version` or `snapshot`
- [x] `snapshot` and `event_version` with `begin`, `end`, their foreign keys and indexes; `event` a view over the rows where `end IS NULL`
- [x] Every write makes one Snapshot and new rows; a step that changes nothing makes none; an edit changes the row ID behind an unchanged key (test through the core interface)
- [x] A test reads a Calendar's Events as they were at each Snapshot (`begin <= N` and `end` empty or `> N`)
- [x] Reading a window's Occurrences uses the partial index (query-plan test)
- [x] The Change Journal's, undo's and the send tests pass unchanged
- [x] `snapshot` and `event_version` are `STRICT`, the flags carry their `CHECK`s; a test writes a value of the wrong type and a flag of 2 and sees each refused
- [x] `GLOSSARY.md` follows: Event Row (`event` is a view), Event Version (no longer the Change Journal's), Server Object and Corresponding Server Object (Event Versions), Recurrence ID as obtained

## Comments

- 2026-11-29: Started from commit 00c4529.
- 2026-11-29: Implemented. Run before 219 and 220, which the plan puts first and are still ready-for-agent; 178 needs neither.
  - **Decisions, for review:**
    - ~~The schema change is a migration appended to `core/src/store/schema.rs`.~~ Decided by the user 2026-11-29: all migrations are squashed into one baseline holding the schema as it is (ADR 0008 allows it before the first release), and later tickets edit it in place. A development Local Store from before fails to open (`NewerLocalStore`) and is deleted.
    - `JournalTransaction::replace` gives back the new Event Version's `EventId` (`#[must_use]`), and the callers in `event/` take it rather than reload by key. Strongest con: a caller that writes `_ =` or `.map(drop)` and then reuses the old ID fails only at run time (`EventNotFound`); `#[must_use]` doesn't see through `?`.
      Reviewed with the user 2026-11-29: ticket 222 makes writes name Events by Combined Event Key, after 182 and before 188. Until then a review checks every write call by hand.
    - The carried ID is the column `journal_event_id`, NULL on an Event's first row and `coalesce(journal_event_id, id)` in the view, so no row is updated after its insert but for its `end`. Strongest con: the Change Journal's lookups by it (`current_event`) can't use an index and read every current row; it lives until 182.
    - Recomputing the derived UTC instants on opening (`history::write_instants`) updates current rows in place, as they are derived from the fields with the build's zone rules and no Snapshot records them. Strongest con: 179's triggers must allow updating `start_utc`/`end_utc` beside `end`.
      Agreed with the user 2026-11-29; recorded in ticket 179 and the layout plan's `event_version` triggers.
    - A Calendar's removal leaves its Event Versions to the `calendar_id` cascade; Snapshots that then hold nothing stay. Strongest con: empty Snapshots in the line until 179/185 decide what a removal records.
    - The window's query reads current Event Versions through `event_version_current_start` as a scan of that index (SQLite's plan: `SCAN event_version USING INDEX event_version_current_start`), not a search by start: the all-day and timed bounds differ, and a bound `start_utc < max(?2, ?4)` didn't change the plan. Strongest con: a window still reads every current Event Version of the shown Calendars, though no old one.
      Kept, with the user 2026-11-29: ticket 223 (needs-triage) holds the options for when a Calendar feels slow.
  - **Tests adapted, not their assertions:** row IDs now change with each write, so five Change Journal unit tests in `core/src/journal/mod.rs` take the ID `replace`/`record` gives back or look the row up by UID; `undoing_a_delete_and_a_create_with_one_uid_together_puts_the_earlier_back` checks the earlier Event's title in place of its row ID. Test arrangements that wrote `event` write `event_version` (it is a view), and one gives each unreadable recurrence ID its own text, as two Exceptions may no longer share one.
  - **New terms:** **Journal Event ID** (`JournalEventId`, `journal/mod.rs`), the never-reused ID by which the Change Journal, undo per Event and the Sent Event Rows name an Event, carried from row to row until 182; **History Write Permission** (`HistoryWritePermission`, `history/mod.rs`), the Calendar History's Write Permission for `DatabaseTransaction::history_sql`.
  - Switched-off tests: none turned off or on.
  - Conformance Breaches: none added; 3 ("The Local Store doesn't enforce that its fields read") narrowed: `event_version` and `snapshot` are `STRICT` with flag `CHECK`s; it stays open for 216, 186 and 210.
- 2026-11-29: Review of 00c4529..34af4e5.
  - **Fixed:** `CODING_STANDARDS.md`'s "Local Store" still said SQL lives only in `core/src/store/`, every write is a method of `DatabaseTransaction`, listed `event` as a guarded table and `journal.rs` as writing the Event Rows. It now names the Calendar History's writes in `history/versions.rs` through the Snapshot Writer, `DatabaseTransaction::history_sql` against the History Write Permission (until 196), and `event_version`/`snapshot` as guarded tables (ADR 0018, "Who may write").
  - **Fixed:** the ID by which the Change Journal names an Event was read twice per write (`JournalTransaction::create`/`replace`/`delete` and again in `SnapshotWriter::put`); `put` and `remove` now give it back with the write (`history/mod.rs`), and `SnapshotWriter::journal_event_id` is private.
  - **Fixed:** a doubled doc line on `JournalTransaction::create`; the `JournalTransaction` reaches its Database Transaction through `database_transaction()` instead of `self.snapshot_writer.database_transaction()` where the borrow allows.
  - **Fixed:** callers discarded `replace`'s new `EventId` three ways (`_ =`, `.map(drop)`, a bare `?;` that `#[must_use]` doesn't see); all write `.map(drop)` now, and `replace`'s doc names that rule.
  - **Fixed:** the box "Every write makes one Snapshot" was tested for create, edit, delete and the every-Occurrence scope edit only; tests now cover a reschedule, an import and an undo (`core/tests/event_versions.rs`) and an Incoming Sync's Propagate, with a sync that changes nothing making no Snapshot (`core/tests/caldav_sync.rs`). They passed at once: the gap was in the tests.
  - **Fixed:** the schema comment names the ADR of each constraint on `event_version`: the `begin`/`end` foreign keys (ADR 0018, "Keeping and dropping"), the two partial unique indexes and the start index (ADR 0018, "Event Versions", "Who may write"), the flag `CHECK`s (`CODING_STANDARDS.md`, "Conformance").
  - **Declined:** a comment beside each constraint rather than in `schema.rs`'s one block comment: the file describes every table in that block. Con: a reader of one `CREATE INDEX` must find its paragraph.
  - **Declined:** renaming `JournalEventModification.event_id` and `TrackedEvent.id`, which hold Journal Event IDs: both go with the Change Journal in 182. Con: they read as row IDs until then.
  - **Declined:** a type for the derived UTC instants `(i64, i64)` that travel through `put`, `put_back`, `insert` and `write_instants`: inherited from the old `write_event`, and no mix-up seen. Con: start and end can be swapped unnoticed.
  - **Declined:** the conformance test in `schema.rs` builds its INSERTs with `format!`: test code over constants, no stored value enters them.
  - **Declined:** `GLOSSARY.md`'s Guard still names only the Change Journal and the Sync Engine though `history` holds a Write Permission: the review leaves `GLOSSARY.md` as it is, and 196 removes Guards and Write Permissions. Con: the glossary is off by one Guard until 196.
  - **New terms:** **Snapshot Writer** is the layout plan's, not yet in `GLOSSARY.md`; **Snapshot ID** (`SnapshotId`, `history/mod.rs`), a Snapshot by its place in the line; **derived UTC instants** (`history::write_instants`), `start_utc`/`end_utc` computed from the fields with the build's zone rules; **put back** (`SnapshotWriter::put_back`), making an Event Version current again for an Event the Change Journal names, glue until 182; besides 178's Journal Event ID and History Write Permission.
  - Conformance Breaches: none added or ended by the review.

- 2026-11-29: New terms settled with the user: **Snapshot Writer**, **Snapshot ID** and **derived UTC instants** approved; Journal Event ID, History Write Permission and put back left as they are, as they go with 182 and 196.
