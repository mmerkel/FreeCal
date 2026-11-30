# 179: The Snapshot's origin, the line's triggers and the Store Check

**What to build:** The second part of the Calendar History (ADR 0018): every Snapshot records its origin, the schema refuses changes to the line, and the Store Check states the invariants the schema can't. Old ticket 146 (`git show design/snapshot-line:.scratch/freecal-v1/issues/146-snapshots-on-one-line-and-store-check.md`) without what 178 already did, and the core's part of old 172 (`git show design/snapshot-line:.scratch/freecal-v1/issues/172-removing-a-calendar-says-it-cant-be-undone.md`). The Change Journal still records beside it until 182.

- **Origin:** `snapshot.origin`: an action of the user with its `UserAction` (create, edit, delete, and the others today's `TransactionOrigin` names), an import, a Backup restore, an undo (the Change Journal's, until 180's Undo), an Incoming Sync. `TransactionOrigin` (`journal/mod.rs`) becomes the Snapshot's origin type in `history/mod.rs`. The `undoes` column is 180's, `undo_uid` 181's; `Rescheduled` and `MovedBetweenCalendars` are 180's.
- **A step changing several Calendars** (a move, an import into several) is one Snapshot; the Calendars it spans are read from its Event Versions.
- **The First Sync** until 194: each page it writes is an Incoming Sync Snapshot of its own, as every write makes a Snapshot. No special case, and no test asserts one Snapshot per First Sync before 194.
- **Triggers on `event_version`:** refuse every update but `end` from empty to a Snapshot and `begin` to empty; `end = begin` only with an Incoming Sync Snapshot. A comment at each names its rule and ADR.
- **The Store Check** (`store/check.rs`; ADR 0018, "Where the invariants are recorded"): each invariant a named query with one line stating the rule and its ADR, reporting every violation. Now: `end` is after `begin` (or equal, for an Incoming Sync Snapshot); every Snapshot has an Event Version beginning or ending with it; a key isn't begun twice in one Snapshot. Its doc comment says it doesn't cover ADR 0019's invariant on the Incoming Sync. `core/tests/support/Harness` runs it on drop and fails the test on a violation; debug builds run it after every Database Transaction that writes the Calendar History and panic on one.
- **Removing a Calendar** (ADR 0018, "Removing a Calendar"; `Core::remove_calendar`, `delete_local_copy`): its Event Versions go, and Snapshots left with none go with them, in one Database Transaction. Check `caldav_calendars`' `removing_an_account_removes_…_their_history` against this.
- No change to the core interface or to what the user sees.

Spec: US-81; "Calendar History"; "Local Store". ADR 0018 ("Snapshots", "Calendars", "Removing a Calendar", "Where the invariants are recorded"). Layout: "Tables (end state)" (`snapshot.origin`, `event_version`'s triggers); "Seams for `/tdd`", 2; "By phase", P2, 179.

**Blocked by:** 178

**Status:** done

**Effort:** M

- [x] Each kind of write makes one Snapshot with its origin: each user action, an import, a Backup restore, an undo, an Incoming Sync; a move and an import into several Calendars make one Snapshot each
- [x] The triggers refuse each forbidden update (a test per column) and `end = begin` outside an Incoming Sync Snapshot
- [x] The Store Check with its queries; a test per query breaks the invariant by hand and sees it reported
- [x] The Harness runs the Store Check after every test through the core interface; debug builds after every write of the Calendar History
- [x] Removing a Calendar removes its Event Versions and the Snapshots left empty; a Snapshot spanning another Calendar stays

## Comments

- 2026-11-29 (from ticket 178's review, decided by the user): the derived UTC instants `start_utc` and `end_utc` of a current Event Version are a cache of its wall times under the build's time zone rules, recomputed on opening when the rules changed (`history::write_instants`). The update trigger allows changing them, and only them, on a row whose `end` is NULL, beside the updates it allows already; a test checks both that it allows them on a current row and refuses them on an ended one. Strongest con: "an Event Version never changes" has a named exception.

- 2026-11-30 (implementation): Started from commit 05efd7e.
  - **Decision, for review:** the Snapshot Writer deletes, rather than ends, a current Event Version that began in its own Snapshot, and drops its Snapshot at commit if the step left it without Event Versions (`history/mod.rs`, `history/versions.rs::end`). The Change Journal's per-Event undo writes an Event twice in one Snapshot (it undoes later changes first), which the zero-length trigger refuses and the Store Check reports as a key begun twice; so does a step that adds an Event and deletes it again (an empty Snapshot). Strongest con: an Event Version can now be deleted outside a drop or a Calendar's removal, a second exception to "only added and ended", though only for a row no Snapshot's state held.
  - **Decision, for review:** `Harness::arrange_local_store` runs past the `event_version` triggers (drops and recreates them around its SQL, in one transaction), so the ~20 tests that arrange an unreadable stored field with `UPDATE event_version` keep working; `try_arrange_local_store` keeps them. Strongest con: an arrangement can put the Local Store into a state the triggers would refuse without the test saying so.
  - **Decision, for review:** the Store Check runs on drop only for a Local Store the core opened (`Harness::try_open` succeeded) and not after `damage_local_store_file`: a Local Store from a newer FreeCal or a damaged file has no schema to check. Strongest con: a test that never opens the core checks nothing.
  - **Decision, for review:** the recurrence IDs in `key_begun_once_per_snapshot` are compared as stored text, as the unique indexes do, not by Occurrence (ADR 0012). Strongest con: two texts naming one Occurrence begun in one Snapshot aren't reported; 216 reads every Event Version through the reader.
  - **Decision, for review:** `TransactionOrigin` and `UserAction` keep their names in `history/mod.rs`: they are interface types (`types.generated.ts`, whose only change is the doc comment), and the ticket allows no change to the core interface. Strongest con: the Snapshot's origin type carries the Change Journal's name until it is renamed (182 at the latest).
  - **Decision, for review:** no `restore` origin yet: no Backup restore exists, and a variant nobody writes would change the interface for nothing. Ticket 11 adds it (its box "with the restore as its origin"), as 71 tests an import into several Calendars (its box "one Snapshot spanning its Target Calendars"); box 1 is ticked for the writes that exist. Strongest con: the box's restore and multi-Calendar import parts are checked only once 11 and 71 are done.
  - Built: `snapshot.origin` and `snapshot.user_action` with `CHECK`s; the `SnapshotWriter` takes the origin (`SnapshotWriter::open`), a First Sync page's Snapshot is an Incoming Sync Snapshot (`TransactionOrigin::stored_as`); triggers on `event_version`, one per rule; partial indexes on `begin` and `end`; the Store Check (`store/check.rs`) with `end_after_begin`, `snapshot_has_event_version`, `key_begun_once_per_snapshot`, public as `freecal_core::check_local_store` for the Harness, which runs it on drop; debug builds run it in `DatabaseTransaction::commit` whenever the Database Transaction handed out its History SQL; `history::remove_calendar` deletes a removed Calendar's Event Versions and the Snapshots left empty, called by the Change Journal's `delete_calendar_within` until 182. Tests: `store/schema.rs` (triggers, origin `CHECK`s), `store/check.rs` (a test per query), `core/tests/snapshots.rs` (origins, a move, removal, First Sync and Incoming Sync, the Harness failing a test); `caldav_calendars`' `removing_an_account_removes_…_their_history` now also checks that the Event Versions and the empty Snapshots go.
  - Switched-off tests: none turned off or on.
  - New terms: none.
  - Conformance Breaches: none.
