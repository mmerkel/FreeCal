# 188: The server's Current-Version Mark: an Incoming Sync records what the server holds

**What to build:** The server's side of the Calendar History (ADRs 0019, 0023): the server's Current-Version Mark, so that the Local Store holds what each Calendar's server last had as Entry Versions. Old ticket 151 (`git show design/snapshot-line:.scratch/freecal-v1/issues/151-servers-current-version-mark.md`) as written. Propagate still decides what the user's side takes until 189, and the Sender still reads the Unsent Changes until 192.

- **The mark:** `event_entry.server_version`, a composite foreign key (`id`, `server_version`) to `entry_version` (`event_entry`, `id`) (`DEFERRABLE INITIALLY DEFERRED`; decided 2026-12-13, review of the design), on 270's Event row, so it can only name a version of its own Event, and so one per Event by construction; moving it updates the Event's row, never the version. An Entry Version both sides agree on is one row named by both marks (ADR 0023, "Two Current-Version Marks"). No trigger protects it: the foreign key keeps the version (changed 2026-12-13, replacing `entry_version.server_mark` and its delete trigger).
- **An Incoming Sync**, in its Database Transaction: what Propagate takes in is its Incoming Sync Snapshot (179), and the server's marks move to the fetched versions, with their ETags. The marks move only in that Database Transaction (ADR 0019, "The invariant"). The First Sync's pages, until 194, do the same: their versions carry the server's mark.
- **An Outgoing Sync. Glue until 192, named:** each send of a UID that succeeds moves, in the Database Transaction that stores its new ETag, the server's marks of that UID to the user's versions that were sent. No Snapshot is made for it.
- **The stored ETag** is written in the same Database Transaction as the Entry Versions with the server's mark it belongs to. A Server Object FreeCal can no longer read keeps its Entry Versions and loses its ETag, as now.
- **The Store Check** gains: every stored ETag belongs to a UID with Entry Versions carrying the server's mark, and every Entry Version with the server's mark has a stored ETag where its Provider gives one.
- No change to what the user sees.

Spec: US-81; "Calendar History"; "Sync engine". ADRs 0023 ("Event Entries, Entry Versions and Version Spans", "Keeping and dropping", "Removing a Calendar"), 0019 ("The invariant", "Server Objects"). Layout: "Tables (end state)" (`event_entry.server_version`, the Current-Version Marks); "By ticket", 188.

**Blocked by:** 187, 222

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] `event_entry.server_version`; a delete of the version it names is refused at commit, and so is a mark naming another Event's version (a test that writes one by hand)
- [x] After any Incoming Sync, the Entry Versions with the server's mark read as the server's resources do (test against Radicale, also with Unsent Changes in the Calendar)
- [x] The marks and ETags move in the Incoming Sync's Database Transaction only; one that changes nothing makes no Snapshot
- [x] After a send that succeeds, the server's marks of its UID are on the versions sent
- [x] The Store Check's new queries, each with a test that breaks it by hand
- [x] The existing sync, send and undo tests pass unchanged

## Comments
- 2026-12-15 (with the user, from the discussion of 277): `server_version` is the one value on `event_entry`'s row that changes (277); its trigger lets only that column through.
- 2026-12-31 (session 3 of the 0.1 plan): no longer blocked by 185, which isn't in 0.1; the line and the box about dropping moved there.
- 2027-01-01 (build): Started from commit 8e3e068.
- 2027-01-01 (build): Built: each Event Entry's row names the Entry Version the server holds (`event_entry.server_version`). An Incoming Sync moves the marks of each UID it takes in, or finds gone, right after Propagate, in its Database Transaction (`SnapshotWriter::server_holds_current`); a send moves them to the versions sent, in the one storing the new ETag (`server_took`), also where the user changed the Event meanwhile. Neither makes a Snapshot. Tests: `core/tests/server_mark.rs` (Radicale, compared with what a second FreeCal reads), the schema's, the Store Check's and the Sender's unit tests. The existing tests pass; only the one for a change made while its UID is sent gained a check of the mark.
  1. **Decision, for review:** the Store Check asks for more than "a stored ETag": a UID has a CalDAV Server Object, with or without an ETag, exactly when one of its Event Entries has the server's mark (`server_object_has_marks`, `marks_have_a_server_object`). An unreadable resource and a write answered without an ETag have none, and both keep their marks. Alternative: exempt by reason for the missing ETag, which isn't stored. Strongest con: an ETag lost by a bug isn't found, and a UID with marks on only some of its Event Entries isn't either.
  2. **Decision, for review:** an Incoming Sync reads the UID's current versions back after Propagate and marks those, as in 0.1 the user's side is then the server's. Alternative: Propagate returns what it wrote. Strongest con: it is only right while Propagate makes both sides equal; 189 replaces it.
  - **Builds on:** none.
  - **Near misses:** none.
  - **Layout plan:** no departure.
  - **New terms** (code only): `server_holds_current`, `server_took`, `move_server_marks` (new terms), and the two invariant names of decision 1 (new terms).
  - **Switched-off tests:** none. **Conformance Breaches:** none added or ended.
- 2027-01-01: Review of 8e3e068..018d34f. No path was found that leaves a wrong mark: marks and ETags move in one Database Transaction everywhere.
  - **Fixed, Store Check:** a third query, `what_differs_is_unsent` (new term): an Event Entry of a server Calendar whose current Entry Version isn't the one with the server's mark is an Unsent Change, until 192. It finds most of what decision 1's con names (below). The whole core test suite keeps it.
  - **Fixed, names:** decision 1's invariants are now `server_object_has_server_marks` and `server_marks_have_a_server_object`, as the glossary doesn't use "Mark" alone.
  - **Fixed, tests:** the one for a refused write sent no write; a Sender unit test replaces it (refused, and a failed precondition). New ones against Radicale: both sides changed or deleted an Event, an Ignored Resource taking over, an Incoming Sync failing at its last write (marks and ETags both stay), one send of a Recurring Event with a new and a deleted Exception.
  - **Fixed, code and comments:** `move_server_marks` asserts that each mark it sets changes one row. Comments made untrue or incomplete: the Calendar History's and its SQL's headers, `SnapshotWriter`, `server_took`, `server_holds_current`, `CurrentVersions`, `keep`, `ToSend::sent`, `SentEventRows`, and the SQL sentence of `CODING_STANDARDS.md`. One schema test renamed, and a doubled test helper (`put`) shared.
  - **Declined:** `server_holds_current` relies on its callers having made both sides equal, a move of the marks alone that ADR 0019 rules out: glue until 189, now said in its comment. Con: a wrong caller would mark an unsent version.
  - **Declined:** the trigger name `event_entry_never_changes`, the layout plan's. Con: one column does change.
  - **Declined:** the type name `CurrentVersions`, also used for versions sent; its comment says so. Con: the name alone misleads.
  - **Declined:** the last box, though one existing test gained a check: it only adds. Con: not "unchanged" to the letter.
  - **Declined:** a send marks the full version also where the iCalendar Writer left something out (logged), as the ticket says "the versions sent". Con: until 193 reads back, 189's Base differs from the server there.
  - **Declined:** the glossary's "Sent Event Rows" doesn't name the marks: incomplete, not untrue, and it goes with 192. Con: it lags until then.
  - **Decision 1, still for review.** What its con means for losing data:
    - A lost ETag loses nothing: the next Incoming Sync fetches the resource again, and until then a change or delete waits with its Send Failure shown.
    - Marks on only some Event Entries of a UID would need a bug, as one call sets all of a UID's. 282 would then start a new Event Entry for an Exception: its history splits, no content is lost. 189 could act wrongly without telling: bring back on the server an Exception deleted there, or undo the user's delete. The new query finds these where the Event Entry has no Unsent Change; with one, it can't.
    - A mark on a version the user hasn't sent would be the worst case: 189 would take the change for the server's and could overwrite it silently. No query on the stored state can tell it where an Unsent Change is missing too; that Propagate runs right before, and the tests, guard it.
    - On approval, ADR 0023's sentence "every Entry Version with a server's mark having a stored ETag where its Provider gives one" is amended to what the code checks.
  - **Decision 2, still for review:** unchanged.
  - **Near miss:** decision 1, as 282 and 189 build on the marks, but changing it touches only Store Check queries, or one column for the reason an ETag is missing.
  - Decision 2: no `Stop:` and no `Near miss:`, as 189 replaces it.
  - **New terms** (code only), for approval: `server_holds_current`, `server_took`, `move_server_marks`, `server_object_has_server_marks`, `server_marks_have_a_server_object`, `what_differs_is_unsent`.
  - **Follow-up tickets:** none. **Switched-off tests:** none. **Conformance Breaches:** none added or ended.
- 2027-01-01, the user, on decision 1: the Store Check should be more robust here and check all Event Entries of a UID, but FreeCal stores nothing in addition for it. Met by the review's `what_differs_is_unsent`, which checks every Event Entry of a server Calendar from what is stored. The remaining gap, a wrong mark on an Event Entry that is an Unsent Change, follows from storing nothing more. Still open: the sentence of ADR 0023, and decision 2.
- 2027-01-01, the user: decision 1 approved as it is now, with the new terms; ADR 0023's sentence is amended. Decision 2 was replaced by 189.
