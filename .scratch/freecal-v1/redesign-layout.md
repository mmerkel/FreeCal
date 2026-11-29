# Redesign layout: the backend for ADRs 0017 to 0020

The target layout of `core/` (and what `src-tauri/` and the window follow) for tickets 173 to 214 of `redesign-plan.md`: modules and files, main types and tables, the seams where `/tdd` tests sit, and the tests through the core interface that survive the whole redesign. Written by B2 (2026-11-28) from a map of the code at commit `9090586`. A target that tickets may amend, not a contract: a ticket that departs from it edits the section here and adds `(changed in ticket NN: <why>)` (see `.claude/skills/implement-redesign/SKILL.md`).

Pointers are `file:line` at `9090586`, relative to `core/src/` unless they say otherwise. They locate. Read only the lines you change. The names under "New terms" are approved; a ticket that needs another proposes it as CLAUDE.md says.

## New terms

Approved by the user on 2026-11-28, with their renames: Event Version Content, Event Comparison, `Rescheduled` and `MovedBetweenCalendars`. Not yet in `GLOSSARY.md`.

- **Event Version Content**: what one Event Version holds that the comparison reads: the managed fields and the Unimplemented Fields, without its row ID, Calendar or Snapshots. Two Event Versions are equal when their Event Version Contents' canonical forms are (ADR 0018, "Event Versions"). Type `EventVersionContent`.
- **Event Comparison**: the comparison per Occurrence, three ways and by Field Group (ADR 0019, "Whether the server changed"; ADR 0020, "Where both changed"), run over every single Event of one UID at once, with the outcome for that UID. Incoming Sync and Undo both call it. Module `comparison`, function `compare_event`.
- **Snapshot Writer**: the handle through which one Database Transaction makes one Snapshot: Event Versions begin and end through it, and the Snapshot row is written with its first change, never for a step that changes nothing. It replaces the Journal Transaction as the only writer of the user's side. Type `SnapshotWriter`.
- **Incoming Sync Plan**: what one Incoming Sync will write, decided from the fetched Server Objects, the versions with the server's mark and the current ones, before anything is written: per UID, follow the server, keep the user's, agree, Server Event Merge or Server Event Replacement, and the marks and ETags to move. Type `IncomingSyncPlan`.
- **Sides** of the comparison, as type names: `Base` (what both last agreed on: the versions with the server's mark, or what a taken-back Snapshot left), `Ours` (the current versions on the user's side) and `Theirs` (the fetched versions, or the versions a taken-back Snapshot ended). Proposed as plain names inside `comparison`, not glossary entries.
- **`UserAction` values**: `Moved` (a drag or resize in the grid, `journal/mod.rs:119`) is renamed `Rescheduled`, as `Core::reschedule_event` already says, and `MovedBetweenCalendars` is added for the move to another Calendar; both in 180, which first needs the move (ADR 0020, "A move with one side that can't be written").

## Today's code, in brief

| Area | Where | Goes or changes in |
|---|---|---|
| Core interface `Core` | `lib.rs:90`, `impl` :112; events :805–973, undo and journal :1013–1057, `record` :1058, `after_local_change` :1099 | throughout |
| Interface types for TypeScript | each module's `#[cfg_attr(test, derive(ts_rs::TS))]`; collected in `typescript.rs:33` | 174, 180–182, 187, 190, 194 |
| `EventId` | `event/times.rs:14`, `pub(crate)` since 174; 11 files in `core/src` and `src-tauri/src` name it | 174 (interface), 178 (inside) |
| Managed fields | `EventFields` `event/times.rs:249` (no `PartialEq`); `StoredEvent` `store/mod.rs:32`; `RecurrenceId` `event/recurrence_id.rs:26`, compared through `NormalForm` :92 | 177 (`EventVersionContent`) |
| Change Journal | `journal/mod.rs` (1364): `record` :210, `JournalTransaction` :347 (`create` :379, `replace` :394, `delete` :417, `put_back` :433, `writable` :476), `record_journal_event_modification` :506, `hash` :596; `TransactionOrigin` :106, `UserAction` :127 | 178–182 |
| Undo per Event, Dangerous Undo | `journal/undo.rs` (664): `undo` :145, `Plan` :214, `danger` :281, `Planner` :505 | 180–182 |
| Listings, Event History | `journal/list.rs` (311): `event_history` :256 | 182, 184 |
| Unsent Changes | written in `record_journal_event_modification` (`journal/mod.rs:497–509`) via `add_unsent_change` (`store/sql/journal.rs:77`); Sender hooks `sending` :284, `sent` :309, `not_sent` :321; reads `store/sql/mod.rs:295`, :560–645 | 182 (moved), 192 (gone) |
| Event Row writes | `history/versions.rs` through the `SnapshotWriter` (`history/mod.rs`) since 178; `store/sql/journal.rs` (251): journal inserts :81/:101 | 178, 182 |
| Readers | `store/sql/mod.rs` (929): 9 queries read `event`; the window's `shown_events_in` :470; journal readers from `current_event` :540 | 178 (view), 182 |
| Schema | `store/schema.rs`: `MIGRATIONS` :10, baseline :63–195 (`event` :129, journal :156/:161, `unsent_change` :120, `caldav_server_object` :87, `caldav_ignored_resource` :97 with triggers :105–115), `migrate` :278 | most tickets |
| Write Permissions | `JournalWritePermission` `journal/mod.rs:46`, `SyncEngineWritePermission` `sync/mod.rs:262`, test `store/mod.rs:189`; Unguarded Writes `store/sql/unguarded.rs` | 196 |
| Event writes by scope | `event/scope.rs`: `edit_event` :221, `all` :512, `following` :559, `alone` :787; `Loaded::write_paired` `event/mod.rs:413`, `write_exception` :452 | 178 (through the Snapshot Writer) |
| Propagate | `event/mod.rs`: `pair_with_server` :539, `ServerPairing` :595, `propagate_to_event_rows` :904, `fields_over` :995 | 189 |
| Sync Engine entry | `sync/mod.rs`: `sync_calendar` :94, `sync_both_ways` :122, `Recorder` :31, `SendFailure` :221 | 189, 193, 200 |
| Incoming Sync, First Sync | `sync/caldav/incoming.rs` (326): `sync` :32, `first_sync` :60, `incoming_sync` :103, `mirror_and_propagate` :150, `keep` :236 | 189, 194 |
| Mirror, Ignored Resources | `sync/caldav/mod.rs` (515): `read_caldav_resource` :125, `mirror` :223, `ignore` :304; SQL `store/sql/mirror/caldav.rs` (221) | 187 (text goes), 189 |
| Sender | `sync/caldav/sender.rs` (669): `send` :40, `try_send` :132, `sent` :205 | 187, 192, 193 |
| Patching writer | `sync/caldav/resource/` (`mod.rs` 430, `write.rs` 524, `tests.rs` 928) | 176 (new writer beside it; its VTIMEZONE moved to `ical/write/`), 187 (patcher goes) |
| iCalendar reader | `ical/read/mod.rs`: `read_events`, `read_vcalendars`, `read_vevent`, `DROPPED`; `ImportedEvent` `import/mod.rs:123` (changed in ticket 175: the reader moved out of `import/`) | 175 |
| Mass-Change Guard | `mass_change_guard.rs:16`, used only by Dangerous Undo (`journal/undo.rs:325`) | 201 |
| Sync Status | `sync_status.rs`: `OverallState::Conflict` :188 (placeholder), `SyncStatusKeeper` :350 | 190, 194, 202 |
| Shell | `src-tauri/src/main.rs`: 49 commands :105–599 wrapping `Core` one to one; undo and journal :518–553 | follows the interface |

No Conflict code exists today: the Sender's `SendFailure::ServerChanged` (`sender.rs:193`) is the nearest. So no Conflict test is switched off in 189 beyond the ETag group of `caldav_send.rs` already in the plan's table.

## The target module tree

```
core/src/
  lib.rs                    Core: the interface; Events by Combined Event Key (174)
  unimplemented.rs          the tree of Unimplemented Fields, canonical form, prefixes per Provider (175)
  comparison/               EventVersionContent, Field Groups, compare_event (177; mod.rs and tests.rs)
  history/                  the Calendar History: the only writer of the user's side (178–185)
    mod.rs                  SnapshotWriter, Snapshot origins, reading a Snapshot's state
    versions.rs             SQL of event_version and snapshot (moved from store/sql/journal.rs)
    undo.rs                 Undo, redo, Ctrl+Z's choice, asking first (180, 181)
    drop.rs                 dropping Snapshots no root reaches (185)
    event_history.rs        An Event's History (184)
    incoming.rs             IncomingSyncWriter: the one write of an Incoming Sync Snapshot (189)
    conflict.rs             recording, resolving and reading Conflicts (190, 191, 199)
  store/
    mod.rs, schema.rs       the Local Store and migrations
    check.rs                the Store Check (179)
    sql/mod.rs              readers, through the `event` view
    sql/settings.rs         today's unguarded.rs, renamed when Guards go (196)
    sql/caldav.rs           the CalDAV table and Ignored Resources, visible to the Sync Engine only (187, 192)
  event/                    as today; writes go through SnapshotWriter (178); propagate goes (189)
  ical/                     the CalDAV reader and writer (175, 176): read/ (mod.rs, tests.rs), write/ (mod.rs, tests.rs), roundtrip.rs (197);
                            server_texts.rs, real servers' texts for the tests of reader, writer and check
                            (changed in ticket 175: clippy wants read/mod.rs beside its tests; the texts
                            moved out of resource/tests.rs, which 187 deletes; changed in ticket 176: write/ likewise;
                            mod.rs holds what both share: is_name, tree_tzids, and from ticket 220 PROPERTIES; write_resource returns
                            Written, whose left_out the sender (187) logs)
  sync/
    mod.rs                  sync_calendar: one sync activity per Calendar (193)
    plan.rs                 IncomingSyncPlan from compare_event (189)
    caldav/incoming.rs      fetch; Full Fetch; Mark Reconciliation (189, 194, 195)
    caldav/sender.rs        Outgoing Sync from the Current-Version Marks (192, 193)
    caldav/mod.rs           Known Server Resources, Ignored Resources (stays)
  import/                   reads files through ical/ (175)
  mass_change_guard.rs      counts every Outgoing Sync (201)
```

`journal/` goes whole in 182. `sync/caldav/resource/` goes in 187.

## Interfaces designed twice

Decision 8 of the plan asks for "design it twice" on three interfaces. Each names the choice and its strongest con.

### The store of Event Versions: `SnapshotWriter`

- **A, a handle like today's Journal Transaction.** `history::write(core, origin, |w| …)` opens the Database Transaction and gives a `SnapshotWriter` with `put(key, EventVersionContent)`, `remove(key)`, `current(key)` and the reads the edit needs; the Snapshot row is inserted with the first change; nothing changed means no Snapshot. `event/scope.rs` and `import/` keep their shape, calling `w` where they call the `JournalTransaction` today.
- **B, a list of changes.** Callers compute every change up front and call `history::apply(origin, Vec<(CombinedEventKey, Option<EventVersionContent>)>)`.
- **Chosen: A.** B is purer, but the scope edits read and write in turns (`Loaded::write_paired`), and rewriting them all is scope no ticket carries. A keeps one writer for every origin, the way the Journal Transaction is today. Con: the order of `put`s inside one Snapshot is free, so the Store Check (not the type) catches a key written twice in one Snapshot.
- Visibility: `SnapshotWriter`'s SQL lives in `history/versions.rs`, `pub(super)`; nothing outside `history` writes `event_version`, `snapshot` or `conflict` (ADR 0018, "Who may write"). Incoming Sync gets its own handle, `IncomingSyncWriter` (189), because only it moves the server's marks and writes Conflicts: it has no operation that moves marks alone.

### The comparison: `compare_event`

- **A, per single Event.** `compare(base, ours, theirs) -> Outcome` per Occurrence, with the caller handling a Recurring Event against its Exceptions.
- **B, per UID.** `compare_event(base: &UidVersions, ours: &UidVersions, theirs: &UidVersions, on_conflict: OnConflict) -> UidOutcome`, where `UidVersions` maps a recurrence ID (`NormalForm`) to a `EventVersionContent`, and `OnConflict` is `Report` or `Win(Side)` ("… all over the later changes", ADR 0020). The rule that a change to the Recurring Event counts for every Occurrence, and that a Conflict covers the whole UID, live inside.
- **Chosen: B.** Both callers (Incoming Sync and Undo) need the UID-level rules (ADR 0019: "a Conflict on the whole Recurring Event, never combined"), and with A each would rewrite them. Con: the simplest test still builds three maps; 177 adds a helper for one single Event.
- `UidOutcome` (177 settles the variants): per recurrence ID, the version to make current (`Theirs`, `Ours`, a combination) or none, or `Conflict` for the UID. One exhaustive function `field_group(field) -> FieldGroup` over every managed field, without a catch-all (ADR 0019). (Changed in ticket 177: `UidOutcome` is `Decided(BTreeMap<Option<NormalForm>, OccurrenceOutcome>)` or `Conflict`; `OccurrenceOutcome` is `Unchanged`, `Ours`, `Theirs`, `Agreed` or `Combined(Box<EventVersionContent>)`, where a side named with no version there means a deletion. `Win(side)` settles only what would be a Conflict, with the winner's version whole, the whole UID's for a Conflict of the UID; combinations stay combined. The managed fields' groups come from `grouped`, which destructures `EventFields` without `..`; the tree's entries get theirs from `entry_group(name)`.)
- 177 needs neither 178 nor the store: `EventVersionContent` is a value type (managed fields + 175's tree), and 178's row stores it. `EventFields` has no `PartialEq` (`RecurrenceId` hasn't one), so `EventVersionContent` compares through `NormalForm` and the tree's canonical form, never by `derive`.

### The Incoming Sync: `IncomingSyncPlan`

- **A, plan then write.** Inside the Database Transaction, read the server's marks and the current versions of the fetched UIDs, compute a pure `IncomingSyncPlan` with `compare_event`, then `IncomingSyncWriter` writes it.
- **B, write per resource.** The writer compares and writes as each fetched resource comes.
- **Chosen: A.** The plan is a seam the tests reach without a server: each case of ADR 0019's list (server alone, merge, replacement, agree, untrusted base) becomes a unit test of `sync/plan.rs`, and the Radicale tests check the wiring only. Con: two shapes for one step; the plan's types are internal and never reach the interface.
- Both are in one Database Transaction with the fetch's outcome (ADR 0019, "The invariant"); the fetch itself runs before it, as today (`incoming.rs:84`).

## Tables (end state)

All in `store/schema.rs`, in its one baseline migration, which each ticket edits in place (ADR 0008 allows it before the first release; squashed in ticket 178, decided 2026-11-29). No code converts old rows (no real Local Store exists); a development Local Store from before a change is deleted. Each constraint carries a comment naming its rule; the Store Check holds the rest (ADR 0018, "Where the invariants are recorded"). Every table a redesign ticket creates is `STRICT`, so a value of the wrong type is refused when written (`CODING_STANDARDS.md`, "Conformance"; decided 2026-11-28).

| Table | Columns, constraints | Ticket |
|---|---|---|
| `snapshot` | `id` (the line's order), `made_at`, `origin` (user action with its `UserAction`, import, restore, undo, incoming sync, stop waiting), `undoes` → `snapshot` `DEFERRABLE INITIALLY DEFERRED`, `undo_uid` with `CHECK (undo_uid IS NULL OR origin = 'undo')` | 178 (`id`, `made_at`), 179 (`origin`, `undoes`), 181 (`undo_uid`) |
| `event_version` | `id`, `calendar`, `uid`, `recurrence_id` as obtained, the managed fields' columns (today's `event` :129), `unimplemented` (175's canonical form, 186), `begin` → `snapshot` `ON DELETE SET NULL`, `end` → `snapshot` `ON DELETE CASCADE`, `server_mark` (1 or NULL); partial unique index on (calendar, uid, recurrence ID) where `end IS NULL`, another where `server_mark`; index on (calendar, start) where `end IS NULL`. Triggers: no update but `end` from NULL, `begin` to NULL, `server_mark`, and the derived `start_utc`/`end_utc` of a current row (decided 2026-11-29); `end = begin` only with an Incoming Sync Snapshot; no delete of a row with `server_mark` and none of an open Conflict's Snapshot, except in a Calendar's removal | 178 (rows, `begin`/`end`), 179 (triggers), 186, 188 (`server_mark` and its trigger) |
| `event` | a view: `event_version` where `end IS NULL`; `store/sql/mod.rs` reads it unchanged | 178 |
| `conflict` | `id`, `snapshot` → `snapshot` `ON DELETE CASCADE`, `calendar`, `uid`, `resolved_at` (set once, by trigger); insert trigger: Incoming Sync Snapshots only | 190 |
| `conflict_event` | `conflict` → `conflict` `ON DELETE CASCADE`, `recurrence_id`, `last_agreed` → `event_version` `DEFERRABLE INITIALLY DEFERRED` (the drop's edge) | 190 |
| `caldav_server_object` | `calendar`, `uid`, `href`, `etag`, the round-trip mark (197); no text (187); unique (calendar, href), (calendar, uid) | 187, 197 |
| `caldav_ignored_resource` | as today, with its triggers reworded from "mirrored" to "kept" | 187 |
| `calendar` | the sync token with `last_full_fetch` beside it (195); the First Sync flag columns go (194); the "writes refused" state (200) | 194, 195, 200 |
| goes | `journal_transaction`, `journal_event_modification` (182), `unsent_change` (192), the `event` table (178, now a view) | |

The Current-Version Marks: the user's is `end IS NULL`, the server's is `server_mark`; the ETag sits in `caldav_server_object`, keyed by Calendar and UID, written in the same Database Transaction as the mark (ADR 0018, "Who may write").

## Seams for `/tdd`

1. **Pure, unit tests in the module**: `unimplemented.rs` and `ical/` (175, 176, 197, 210); `comparison.rs` (177); `sync/plan.rs` (189, 195, 198); `history/drop.rs`'s choice of Snapshots (185), given a small Local Store.
2. **The core interface** (`Core`, through `core/tests/support/Harness`): every behaviour the user sees. From 179 the Harness runs the Store Check after each test (on drop of the `Harness`, failing the test on a violation), so every scenario checks the invariants.
3. **The core interface against a server**: `core/tests/support/radicale.rs` (`Radicale`, `RewritingProxy`), for sync wiring, ETags and refusals (189–201).
4. **The window**: `src/test/fakeCore` and the App tests, unchanged in approach.

## Tests through the core interface that survive the whole redesign

These files stay green from 173 to 214 with at most mechanical changes (174's key in place of `EventId`, helpers in `core/tests/support/` following): `caldav_accounts`, `caldav_discovery`, `caldav_calendars`, `clock`, `settings`, `sidebar_state`, `view_state`, `local_account`, `local_store`, `local_calendars`, `event_times`, `import`, `events`, `sync_timing`. They are the regression net while other tests are switched off: a ticket that has to change one beyond that has departed from the plan and says why. The plan's "Test sorting" lists the rest.

## By phase

Tickets in each phase in the recommended order of implementation, which may differ from the numbering; this list is the one place that order is written. `/code-review-redesign` ticks a ticket's box when its review is committed.

### P0

- [x] **173.** A script beside the pre-commit hook (`.husky/pre-commit`, which lists the checks) that greps `#[ignore` and `it.skip` / `describe.skip` / `test.skip` over `core/`, `src-tauri/` and `src/`, and refuses a bare one, a note not of the form `until ticket NN: <why>`, or an NN whose file in `.scratch/freecal-v1/issues/` is missing or `**Status:** done` or `wontfix` (wontfix added in ticket 173). No backend module. Built as `.husky/switched_off_tests.py`, tested by `.husky/test_switched_off_tests.py`; the frontend note is a comment `// until ticket NN: <why>` on the line right before the skip. The keyring test of `src-tauri/src/keyring.rs`, which needs a desktop session, names ticket 28 (packaging). The check runs on every commit, not only those staging code (changed in ticket 173: marking a ticket done can break it).

### P1

- [x] **174.** `Core`'s event functions (`lib.rs:805–973`) take and return `CombinedEventKey` (glossary; today in the store, `store/mod.rs`) in place of `EventId`; `Event` (`event/mod.rs:58`) carries its key. `EventId` stays as `pub(crate)` inside `event/` and `store/` until 178 makes it the Event Version's row ID. `src-tauri/src/main.rs` and `src/core/*` follow; `src/test/ids.ts` makes keys. `original_server_data` (`lib.rs:819`) takes the key too, until 187 removes it.
  - The key is one opaque string on the wire, the JSON array `[calendar_id, uid, recurrence_id_as_obtained]`, branded `CombinedEventKey` in TypeScript (`store/mod.rs:81`, its own `Serialize`/`Deserialize`); the core reads it back as untrusted. Two keys are equal when their parts are, the recurrence ID as obtained. (changed in ticket 174: the plan left the wire form open; one string keeps it opaque to the window, which compares whole keys only.)
  - `Opened::load` (`event/mod.rs:626`) finds the Event of a key: the Recurring Event or single Event for no recurrence ID, else the Exception on the same Occurrence by Normal Form. `Opened::load_row` (`:647`) stays for the core's own row IDs until 178. (changed in ticket 174: the plan named no lookup.) A key whose recurrence ID doesn't read is refused when the core reads it back, so no key compares recurrence IDs as text. (changed in ticket 215: a `RecurrenceId` always holds the start it names; the Local Store and the window refuse one that doesn't read.)
  - `Occurrence` carries `combined_event_key` in place of `event_id` (`event/mod.rs:148`). `ListedJournalEventModification` loses its `event_id`: the window doesn't use it. `UndoTarget::Event` carries a key without a recurrence ID, since undo per Event takes every row of the UID. `CoreError::EventNotFound` and `OccurrenceNotFound` carry no ID. (changed in ticket 174: the plan didn't cover the listings, the undo target or the errors.)
  - In the window, `gridId` (`src/lib/gridDrag.ts:30`) is the one function making FullCalendar's ID, from the key and the Occurrence's recurrence ID; the grid hands the key back in `extendedProps`, and a refused drag finds its Occurrence by `gridId`. The shell's commands take the key as `key`.
  - Tests find an Event's row with `support::event_row(&key)`, an SQL condition, in place of `WHERE id = …`. (changed in ticket 174: the row ID no longer reaches the tests.)
- [x] **215.** (added 2026-11-28, from the review of 174) `RecurrenceId` (`event/recurrence_id.rs`) always holds the start it names; reading one from text can fail, at the Local Store and at the window's keys only. `RecurrenceId::same_unreadable` goes, and with it the branches where an unreadable one pairs with nothing (`Opened::load`, the Normal Form's `Option`).
- [x] **175.** New `unimplemented.rs`: `UnimplementedFields` (a tree of named entries, serde, canonical form with sorted entries), prefixes per Provider. New `ical/read.rs`: the CalDAV reader, built from `import/mod.rs:402` (`read_events`), returning `ImportedEvent`s with their `UnimplementedFields`; the import reads through it too, so `.ics` files keep `ical:` entries. Its precise rules and what they drop on purpose are listed beside them (ADR 0017). Pure; tests in `ical/read.rs`. (Changed in ticket 175: the reader is `ical/read/mod.rs` with `read/tests.rs`; it fills the tree into a new field `ImportedEvent::unimplemented` and returns the RFC violations in `ReadFile::violations`, which the import and the Incoming Sync write to the Log; `Time`, the zone reading and `windows_zones.rs` moved with it; `rule::imported` returns the rule alone, the reader handling `EXDATE`; the servers' texts are `ical/server_texts.rs`.)
- [x] **176.** New `ical/write.rs`: one resource from a UID's single Events as managed fields plus tree, VTIMEZONE (from `resource/write.rs:388`), folding and CRLF, the writer's fresh `DTSTAMP`/`LAST-MODIFIED`; `SEQUENCE` from the tree. Takes over the cases worth keeping from `resource/tests.rs` (hostile Event Rows, folding, VTIMEZONE). Not wired to the Sender yet (187). (Changed in ticket 176: the writer is `ical/write/mod.rs` with `write/tests.rs`, as clippy wants for the reader; its entry is `write_resource(uid, &[(&EventFields, &UnimplementedFields)], now)`, which 187 may feed from 177's `EventVersionContent`; the VTIMEZONE code moved there and the patching writer calls `vtimezone_text` until 187, but keeps its own writing of the managed properties (`Group::write`), which 187 deletes with it.)
- [x] **177.** New `comparison.rs` as designed above. Pure. (Changed in ticket 177: the module is `comparison/mod.rs` with `comparison/tests.rs`, as clippy wants; `UidVersions::new(contents) -> Option<UidVersions>` keys each side against its own Recurring Event and refuses two versions for one Occurrence; `NormalForm` derives `Ord` to key the maps.) (changed in ticket 225: `UidVersions::new` returns `Result<Option<UidVersions>>`, a Recurring Event whose time doesn't read is `CoreError::UnreadableEventTime` rather than keying its Exceptions as if there were none.) (changed in ticket 231: back to `Option<UidVersions>`, since a stored time always reads.)

### P2

- [x] **178.** New `history/` with `SnapshotWriter`: `event_version` the table, `event` a view, and a bare `snapshot` table (`id`, `made_at`) so that `begin` and `end` refer to a Snapshot from the first row on. Every write through the `SnapshotWriter` makes one Snapshot and ends the rows it replaces; a placeholder for `end` would be glue that 179 deletes. The `JournalTransaction` (`journal/mod.rs:338`) calls the `SnapshotWriter` for its row writes, and the Change Journal keeps recording beside it. `EventId` is the Event Version's row ID and changes with every write; callers in `event/` reload by key. (B2 moved `begin`/`end` here from 179; see the plan's "Changes to the draft phases".) (changed in ticket 178: the migrations are squashed into one baseline holding the schema as it is; `JournalTransaction::replace` returns the new `EventId` and callers in `event/` use it rather than reload by key; the carried ID is the column `journal_event_id`, NULL on an Event's first row and shown by the view as `coalesce(journal_event_id, id)`, with the type `JournalEventId` (`journal/mod.rs`) and its readers `current_event`/`journal_event_id` in `store/sql/mod.rs`; the `history` module gets its SQL through `DatabaseTransaction::history_sql`, gated by a `HistoryWritePermission` as the Change Journal's is by `JournalWritePermission`; `history::write_instants` updates the derived UTC instants of current rows in place, as no Snapshot records them; a Calendar's removal leaves its rows to the `calendar_id` cascade; changed in its review: `SnapshotWriter::put` and `remove` give back the carried `JournalEventId` with the write, so the `JournalTransaction` reads it nowhere else.)
- [x] **219.** (added 2026-11-28, runs before 178) `EventFields.exdates` (`event/when.rs`), and `ImportedEvent.exdates` with it, become `ExcludedDates` (`event/excluded_dates.rs`), a set of recurrence IDs in the Normal Form, each naming a start, read once with the row through its `FromSql` and written through its `ToSql` (`store/sql/mod.rs`), as `RecurrenceId` is; the column stays text, sorted without repeats. (changed in ticket 219: the set got a module of its own, the only code that splits or joins the text; `rule::exdates_of`, `split_ids`, `with_exdate`, `exdates_where` and `moved_id` are deleted rather than made private.)
- [x] **220.** (added 2026-11-28, runs before 178) `ical/mod.rs` gains `PROPERTIES: &[PropertyRule]`, one Property Rule per name with its `ManagedField`; the reader, the writer and `comparison::entry_group` (which maps a `ManagedField` to its Field Group) read it, and `DROPPED` is derived from it; the reader exports a predicate per managed property whose reading depends on its value, and the writer's `is_time` goes. (changed in ticket 220: a rule's key is its path as `DROPPED` wrote it (`VEVENT.DTSTART;TZID`, `VCALENDAR.VERSION`, `VCALENDAR`, `*`), so parameters and calendar-level components have rules too and `TIME_PARAMETERS` goes; `PropertyRule.field` is an `Option<Field>`: `Read(ManagedField)`, or `KeptWith(ManagedField)` for what the tree keeps that the comparison groups with a field (`X-ALT-DESC`, a kept `VTIMEZONE`); `PropertyRule.component` tells a component's rule from a property's of the same name (changed in ticket 220's review: `Field::Unmanaged` read like the avoided "unmanaged fields", and a calendar-level `BEGIN:VERSION` was dropped by `VERSION`'s rule); `dropped` is a `Dropped` with its reason and, for `CALSCALE`, the one value dropped; `DROPPED` is a `LazyLock` over the table, so its test reads it unchanged; `CALENDAR_LEVEL` names the tree's entries written outside the `VEVENT`; the reader's predicates are `read::reads_as_rule` and `read::reads_as_excluded_dates`, which the writer asks of an entry as `write::as_written` writes it (changed in ticket 220's review), and `RECURRENCE-ID` has none, since 215 the reader takes the first one whatever it holds; the once-only column is left to 216.)
- [x] **224.** (added 2026-11-29, ADR 0021) A panic hook writes the panic to the Log; each discarded failure in `src-tauri/src/` is no failure by the ADR or reported by its order.
- [x] **225.** (added 2026-11-29, ADR 0021, runs before 186 and 187) The same for `ical/`: failing where Event content would be lost, else returned (`DROPPED`, an RFC violation, a `Result`), else a Log line.
- [x] **229.** (added 2026-11-29) A Local Store Malfunction stops FreeCal (ADR 0021, case 1). The Local Store's Event-row reader (`event_fields`, `store/sql/mod.rs`) reads every column through `column` and asks `EventFields::unreadable_field` (`event/when.rs`) for the times and the rule; one that doesn't read panics through `malfunction(StoredRow, field)`, naming the table, the row's ID and its Calendar's ID. The same for an Unsent Change's recurrence ID (`unsent_changes_of`) and for SQLite reporting its file damaged (`From<rusqlite::Error> for CoreError`, `error.rs`). The shell's panic hook (`log_panics`, `src-tauri/src/main.rs`) ends the process. 230 rescues from the panic; 231 and 232 replace `unreadable_field` by parsing in the reader.
- [x] **226.** (added 2026-11-29, ADR 0021, runs before 231) The same for the rest of the core, leaving out `journal/` and `sync/caldav/resource/`, which go; a server's answer that doesn't read is a Sync Error or a returned error.
  - Every stored value the Local Store's readers read (`store/sql/`) goes through one reader, `stored(row, index, StoredRow)` (`store/sql/mod.rs`), which stops FreeCal through `malfunction` on a value that doesn't read, naming the column from the query; a stored type with its own form reads through its `FromSql` (`Provider`, `Colour`, `View`, `Appearance`, `SyncOutcome`, `SendFailure`, the attendees, the switches, the sidebar width). `StoredRow` names every table by its row ID, its Calendar's ID where it has one (`Option`). `readable`, `integer`, `text` and `column` go. (changed in ticket 226: 229's `column` read the Event fields only, and `journal_event_modification` was named by its Journal Event ID.)
  - The CalDAV client's readers of a server's answer (`member`, `available_calendar`, `fetched`, `calendar_zone`, `caldav.rs`) return `Result`: a response FreeCal can't read or follow is `CoreError::NotCalDavServer`, never skipped.
- [x] **227.** (added 2026-11-29, ADR 0021) The window's failures: a core command writes a `warn` Log line for the window, at most 100 per run (`Core::log_window_failure`, `core/src/lib.rs`, counting through `WindowLogLines` in `core/src/logged.rs`, tested there; the shell's `log_window_failure`); the window calls it through `logFailure` (`src/lib/logFailure.ts`); a core error is told apart by `isErrorCode` (`src/core/types.ts`); each `catch` in `src/` is no failure or reported by the ADR's order; `CODING_STANDARDS.md`, "Failures", gains the window's patterns.
- [x] **231.** (added 2026-11-29, runs after 226, before 179) The Local Store's Event-row reader (`event_fields`, `store/sql/mod.rs`) parses the start, the end and their zones into typed values held by `StoredWhen` (`event/when.rs`); the time checks of `EventFields::unreadable_field` go. The uses of an Event's times (`event/when.rs`, `event/rule.rs`, `event/scope.rs`, `comparison/`, the writers) take them parsed; `CoreError::UnreadableEventTime` goes or stays only for a time an edit makes. A stored time writes back as the same text. (changed in ticket 231: `StoredWhen` and `ImportedWhen` became one enum, `EventTimes` (new term, `event/when.rs`, exported for the import's preview), `AllDay { start, end }` dates and `Timed { start, start_zone, end, end_zone }` wall times with `Tz`; the interface type `When` became `ShownTimes` (new term), and `to_when` `to_shown`; the text of its columns is `EventTimesText` (new term), read by `EventTimes::read` and written by `EventTimes::columns`, which the reader, both writers (`history/versions.rs`, `store/sql/journal.rs`), the Journal's hash and the comparison's forms use. A value reads when it parses; the round-trip test checks the writer. `CoreError::UnreadableEventTime` went entirely: no time an edit makes needs it. `rule.rs` lost its own parsing (`first_start`, `last_end`, `start_zone`, `unreadable`), and `Loaded::sorted`, `Loaded::rid_of`, `moved_with`, `rule::moved_original`, `rule::moved_dates`, `rule::first_original` and `UidVersions::new` no longer return an error.)
- [x] **234.** (added 2026-11-29, from the review of 231; runs after 231, before 232) The code names an Event's times by their terms: `times` for Event Times, `shown_times` (`shownTimes` in TypeScript) for Shown Times, the interface fields of `Event`, `EventDraft` and `Occurrence` included; `event/when.rs` becomes `event/times.rs` and `src/lib/when.ts` `src/lib/shownTimes.ts`. Later tickets' lines naming `event/when.rs` or a `when` field mean the renamed ones. (changed in ticket 234: the renames are `EventFields.times`, `Edited.times`, the Event Comparison's `Times.times` and `ImportedEvent.times` (Event Times); `EventDraft`, `Event` and `Occurrence`'s `shown_times`/`shownTimes` and the shell's `reschedule_event`/`reschedule_occurrence` argument `shown_times` (Shown Times); `Loaded::recurring_times`, `ReadTimes`/`read_times` and the zones' `times` (`ical/read/mod.rs`), `ManagedField::Times` (`ical/mod.rs`) and the CalDAV resource writer's `Group::Times`; a value of `EventTimesText` is `times_text` (the reader, both writers and the Journal's hash). In the window `ShownTimesFields`, `shownTimesOf`, `shownTimesOfSelection`, `shownTimesAfterDrag`, `shownTimesForShortcut`, `describeShownTimes`, the grid's `extendedProps.shownTimes` and the editor's `shownTimesFields` state; `fieldsOf` keeps its name. `schemeWhenShown` (`App.settings.test.ts`) stays: it is the colour scheme at the moment the window is shown, not an Event's times.)
- [ ] **232.** (added 2026-11-29, after 231 and 234) The reader builds the rule with its excluded dates once, kept beside the text the writers send; `unreadable_field` goes. `rule::written`, `rule::span` and `OccurrenceStarts::new` (`event/rule.rs`) take the built rule. Every Event Row read is the full read, finding an Exception by recurrence ID (`Opened::load`, `event/mod.rs`) included; no partial reader. 216's check that every Event Version's fields read becomes reading each through `event_fields`.
- [ ] **179.** The Snapshot's origin and the line's rules: the insert and update triggers on `event_version`; `TransactionOrigin` (`journal/mod.rs:98`) becomes the Snapshot's origin type in `history/mod.rs`, First Sync pages write Incoming Sync Snapshots. `store/check.rs`, the Store Check, and the Harness running it. The core's part of removing a Calendar (`Core::remove_calendar`, `lib.rs` :693–804; `delete_local_copy` :753) deletes its Event Versions and empty Snapshots.
- [ ] **216.** (added 2026-11-28, runs after 179) `store/check.rs` gains a check in Rust that every Event Version's fields read; `ical/write/mod.rs`'s `write_resource` reads its text back in tests and debug builds and compares the round trip with what went in; the reader leaves out a second copy of a once-only property, a column of 220's `PROPERTIES` (`DROPPED`).
- [ ] **180.** `history/undo.rs`: `Core::undo_snapshot`, `Core::ctrl_z`, `Core::redo` (names for 180 to settle), using `compare_event` with `Base` = what the taken-back Snapshot left, `Ours` = current, `Theirs` = what it ended. New interface types, added to `typescript.rs:33` beside the old ones; the window doesn't call them until 183. Today's `Core::undo` (`lib.rs:1013`) and `journal/undo.rs` stay until 182.
- [ ] **181.** `history/undo.rs` grows the left-out Events (`LeftOut { key, reason }`), limits to one UID (`snapshot.undo_uid`), moves with one side unwritable (the Snapshot's `UserAction::MovedBetweenCalendars`), and `OnConflict::Win`.
- [ ] **182.** Delete `journal/` (`mod.rs`, `undo.rs`, `list.rs`), `store/sql/journal.rs`'s journal parts, the journal tables, `Core::undo`/`change_journal`/`journal_transaction_events`/`undo_history` (`lib.rs:1013–1057`) and their commands (`src-tauri/src/main.rs:518–553`), the window's Change Journal dialog and History button. **Unsent Changes until 192** (the plan's open question): the write is today one call in `record_journal_event_modification` (`journal/mod.rs:497–509`, about 12 lines), computed from the previous and new versions, not from journal rows. 182 moves it into the `SnapshotWriter`: each Event Version begun or ended by a Snapshot whose origin isn't an Incoming Sync adds its Combined Event Key to `unsent_change`. `sending`/`sent`/`not_sent` (`journal/mod.rs:284–335`, about 50 lines) move to `sync/caldav/sender.rs` and compare the Event Versions' row IDs in place of the hash, since a row never changes. Little code, moved rather than written: the exception to decision 1 holds, and 192 deletes it with the table.
- [ ] **222.** (added 2026-11-29, runs after 182 and before 188) The `SnapshotWriter`'s `put` and `remove` name the Event Version they replace by Combined Event Key and find the current one by Normal Form; edits in `event/` (`scope.rs`'s `all`, `following`, `write_over`; `event/mod.rs`'s `write_exception`) and `Core::edit_whole`/`edit_occurrence` (`lib.rs`) carry keys and read the edited Event back by the key the step gives; `Opened::load_row` goes. `EventId` stays inside `store/` and `history/`, as ADR 0018 ("Event Versions") says every caller names an Event by key.
- [ ] **221.** (added 2026-11-28, runs before 183) The Window Model keeps the one current key of the open Event, which the details, the editor and the grid's selection read; `Core`'s Occurrence functions (`lib.rs`, `edit_occurrence` … `delete_occurrence`) take a `RecurrenceId` read when deserialized, as the key's is. See `CODING_STANDARDS.md`, "Conformance".
- [ ] **183.** Window only, on 180's and 181's types.
- [ ] **184.** `history/event_history.rs`: the versions of one key's UID in the order of `begin`; `Core::event_history` takes the key.
- [ ] **185.** `history/drop.rs`: roots (90 days; later 188 the server's mark, 190 open Conflicts) and edges (Undo → taken back; later 190 Conflict → Last Agreed Version), run where `journal::record` prunes today (`journal/mod.rs:202`, `delete_journal_before`), i.e. at the start of a write, or once a day; 185 decides and says which.
- [ ] **186.** `event_version.unimplemented`; the reader's tree reaches the row through the Incoming Sync and the import; the scope edits carry it (ADR 0017, "What is in the tree"); An Event's History says "changed in fields FreeCal doesn't show".
- [ ] **187.** The Sender (`sender.rs:132`) builds every resource with `ical/write.rs` from the Event Versions of the UID; `sync/caldav/resource/` and `caldav_server_object`'s text go; `Core::original_server_data` and the window's view of it go. Propagate (`event/mod.rs:904`) reads the fetched `ImportedEvent`s, not stored text, so it stays until 189.
- [ ] **233.** (added 2026-11-29, from the review of 226, after 187) The CalDAV table and the Ignored Resources hold every href as its path, made by `member_url` (`caldav.rs`), so `changes`' map of held resources can't keep one of two hrefs of a resource without a word.
- [ ] **218.** (added 2026-11-28, after 186 and 187) Ticket 122's rule moves from the patching writer (`Group::write`, `sync/caldav/resource/write.rs`, which 187 deletes) to the edit path that 186 sends through the `SnapshotWriter`. When a user's edit changes the description, one function removes the `ical:X-ALT-DESC` entries from the new Event Version's Unimplemented Fields. Every scope edit uses that function. Undo and the Incoming Sync don't drop anything.

### P3

- [ ] **188.** `event_version.server_mark`, its unique index, the delete trigger; Incoming Sync sets it on the rows it writes, the Sender moves it on success. The drop's root (185).
- [ ] **189.** `sync/plan.rs` (`IncomingSyncPlan`) and `history/incoming.rs` (`IncomingSyncWriter`): `incoming.rs:103` and `mirror_and_propagate` :150 become fetch → plan → write in one Database Transaction. Propagate (`event/mod.rs:539–1012`'s pairing and `propagate_to_event_rows`) goes. Every Event changed differently on both sides is a Server Event Replacement for now; the Conflict row comes in 190.
- [ ] **190.** `conflict`, `conflict_event`, their triggers; the plan's Conflict branch writes them; `sync_status.rs:188` `OverallState::Conflict` becomes real; the window's sync display follows. Drop's root and edge (185).
- [ ] **191.** `history/conflict.rs`: resolving (keep the server's version; restore mine = 181's Undo limited to the UID; any later change sets `resolved_at`).
- [ ] **192.** `sender.rs`: what to send is the difference between the two marks (a reader in `history/`), not `unsent_change`; the table, 182's write and the Sender's hooks go; the Unsent Changes the window shows are derived (`store/sql/mod.rs:560–645` rewritten).
- [ ] **193.** `sync/mod.rs:122` (`sync_both_ways`): one activity per Calendar; read-back without ETag; the server's form in the sent one's place (`history/` writes the new row with the sent one's `begin`/`end`).
- [ ] **228.** (added 2026-11-29, ADR 0021, after 190 and 193) A repeating failure is logged once: where a Sync Error begins or changes its kind in the Sync Status, not where a try fails.
- [ ] **194.** `incoming.rs:60` (`first_sync`) goes: no sync token means a Full Fetch through 189's path; a Calendar is added empty; the First Sync flag columns and `unguarded.rs`'s `finish_*_sync` (:106–152) go; the window drops the flag.
- [ ] **195.** `last_full_fetch` beside the sync token; Mark Reconciliation as the next Incoming Sync after 7 days; the untrusted base as a case of `sync/plan.rs`.
- [ ] **196.** Write Permissions go: `JournalWritePermission`'s remains, `SyncEngineWritePermission` (`sync/mod.rs:262`), the test `store/mod.rs:189`; Rust visibility (`pub(super)` in `history/`, `pub(in crate::sync)` for `store/sql/caldav.rs`) takes their place; `unguarded.rs` is renamed.
- [ ] **197.** `ical/roundtrip.rs`: write back in memory and compare; the mark in `caldav_server_object`; a note in the details.

### P4

- [ ] **198.** `sync/plan.rs`: the merge branch, with `compare_event`'s combination; zero-length Event Versions through `IncomingSyncWriter`.
- [ ] **217.** (added 2026-11-28, after 198) Inside `compare_event` (`comparison/mod.rs`): when the base has no Exception for an Occurrence and both sides created one, the base's Recurring Event provides a stand-in base Exception. It's built by the same code an edit of one Occurrence uses (`Changing::occurrence`, `event/scope.rs:282`), shared rather than copied, and its Unimplemented Fields are what a new Exception holds after 186. If there's no stand-in (no Recurring Event, or the rule doesn't give that Occurrence), the result is a Conflict, as before.
- [ ] **199.** `history/conflict.rs`: what each side changed, per Field Group, from `last_agreed`.
- [ ] **200.** Sync Error "writes refused" in `sync_status.rs`; privileges read on Poll (`remote.rs:97`, `server_read_only`); the "Stop waiting" Snapshot origin.
- [ ] **201.** `mass_change_guard.rs` counts every Outgoing Sync in `sender.rs`, reading Snapshot origins from `history/`.

### P5

The window tickets change `src/` and add only the core readers they need (counts for 209, the Calendar History's listing for 207, in `history/`).

- [ ] **202.** Status Marks on the sidebar's lines, the Unsent Mark on lines and chips, the progress of a long sync. "Sync status changed" carries whether a Calendar has unsent changes (from 192's marks), the count of open Conflicts (190) and the progress, which the Sync Engine reports through the Running Sync; the unsent count leaves the core interface.
- [ ] **203.** Window only: the Sync Error mark's "Send" on a paused Calendar (201) and the "writes refused" bar with "Stop waiting" (200), through the Window Dialogs (`src/lib/windowDialogs.svelte.ts`).
- [ ] **204.** The Conflict badge on chips. The core's one addition: the Occurrence gains whether its Calendar and UID have an open Conflict, read from 190's `conflict` rows.
- [ ] **205.** Window only: the Conflict list dialog, one Conflict's two sides with 199's changes, and the choices (191's keep and restore).
- [ ] **206.** Window only: the Conflict bar (reusing 203's bar component), the Conflict toast, and the merge toast for 198's Server Event Merges.
- [ ] **207.** The Calendar History window: a reader of its own in `history/` lists Snapshots of all Calendars, one, or the user's own, newest first, in pages; "Undo" per line (180) and "Undo this Event" (181).
- [ ] **208.** Window only: the dialog choosing Available Calendars to add, from the Account dialog (`src/lib/AddAccountDialog.svelte`) and "Manage Calendars…" (`src/lib/ManageCalendarsDialog.svelte`).
- [ ] **209.** Removing a Calendar says it can't be undone: a reader in `history/` counts its Events, its Events not yet sent (as 192 derives them) and the date of its last Backup (ticket 11).

### P6

Google: `google/` beside `ical/`, with `google_server_object` keyed per Event, as ticket 26 had it; the layout of `google/` is left to 210 and 211, which add it here.

- [ ] **210.** New `google/` beside `ical/`: Google's reader (`google/read.rs`), giving the CalDAV reader's type with `google:` entries in the tree; the neutral names of ADR 0017, which 175's reader and 176's writer then use; a Google recurrence ID stored in the iCalendar form. 210 adds `google/` to the module tree above.
- [ ] **211.** (no blocker in the redesign, can go anywhere) A Google Account: browser login (loopback redirect, PKCE) with its tokens in the keyring (`keyring.rs`), its Available Calendars, removal, and a fake Google server for tests. The Account and its HTTP client in `google/`; the loopback listener in `src-tauri/` if the core can't run it. 211 adds its part to the module tree above.
- [ ] **212.** Google Calendars added and pulled, read-only: `google_server_object` keyed per event resource (212 adds it to "Tables (end state)"), the sync token with the Calendar, the Incoming Sync through 189's `IncomingSyncPlan` and `IncomingSyncWriter`; `core/src/sync/google/` joins the Sync Engine's Provider `match` (`sync/mod.rs`).
- [ ] **213.** Google's writer (`google/write.rs`) and the Outgoing Sync to Google through 192's marks and 201's guard; the interface the two Providers' Sync Engines share is designed here and recorded above.
- [ ] **214.** Window and `google/`: an expired login's "Log in again"; the export writes `google:` entries as `X-GOOGLE-` properties and the import reads them back.

### Not scheduled

Needs triage; not part of the order.

- [ ] **223.** (needs triage, taken up when a real Calendar feels slow) A window reads only the Event Versions it shows: a lower bound from the longest single Event, or an R*Tree index on the current Event Versions.
- [ ] **230.** (needs triage, grilled before it is built; blocked by 229 and ticket 11) Rescue from a Local Store Malfunction: a dialog naming what can't be read, and remedies such as reloading a Calendar from the server or restoring it from a Backup.
